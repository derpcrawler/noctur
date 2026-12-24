//! Whether the core has the TUN it was asked for.
//!
//! A TUN that cannot start does not stop the core: it prints a line, sets its own `tun.enable` to false
//! and keeps running, so Noctur would show Connected while traffic goes out directly. The running config
//! is therefore read after every start and reload with the TUN on. When the TUN is off there, the config
//! is applied once more after a moment; a TUN that is still off is switched off in Noctur too, with the
//! core's reason, and the config is applied without it, which closes the ports when nothing else is on.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::error::Error;
use crate::event::{Event, TunProblem};
use crate::noctur::Noctur;
use crate::yaml::Map;

const TUN_ERROR: &str = "Start TUN listening error: ";

/// The core's reason in a line of its log, which reads `time="..." level=error msg="..."`, after the words
/// `start`. Only a message that is the core's own from its start counts: others repeat text of servers and
/// providers, in which a quote is written as \".
pub(crate) fn core_error<'a>(line: &'a str, start: &str) -> Option<&'a str> {
    let (fields, message) = line.split_once(" msg=\"")?;
    let reason = message.strip_prefix(start).filter(|_| fields.ends_with("level=error"))?;
    Some(reason.trim_end().trim_end_matches('"'))
}

/// Whether the core lacks the right to make a TUN: "configure tun interface: Connect: operation not permitted"
/// on macOS, the same without "Connect" on Linux.
fn is_not_permitted(reason: &str) -> bool {
    reason.contains("configure tun interface: ") && reason.contains("operation not permitted")
}

#[derive(Default)]
pub struct TunCheck {
    latest: AtomicU64,
    reason: Mutex<String>,
}

/// The check of one start or reload. A newer one makes it void, since that has its own.
pub struct Ticket(u64);

impl TunCheck {
    pub fn begin(&self) -> Ticket {
        self.reason.lock().unwrap_or_else(PoisonError::into_inner).clear();
        Ticket(self.latest.fetch_add(1, Ordering::SeqCst) + 1)
    }

    fn current(&self) -> Ticket {
        Ticket(self.latest.load(Ordering::SeqCst))
    }

    fn is_latest(&self, ticket: &Ticket) -> bool {
        self.latest.load(Ordering::SeqCst) == ticket.0
    }
}

impl Noctur {
    /// Reads a line of the core's log for the reason a TUN did not start.
    pub(super) fn read_tun_line(self: &Arc<Self>, line: &str) {
        let Some(reason) = core_error(line, TUN_ERROR) else { return };
        *self.tun_check.reason.lock().unwrap_or_else(PoisonError::into_inner) = reason.to_owned();
        // Every start and reload waits for its providers when this line comes, so the problem is
        // reported here, once.
        if is_not_permitted(reason) && self.providers.end_all(&Error::TunNotPermitted) {
            let (noctur, ticket) = (self.clone(), self.tun_check.current());
            tokio::spawn(async move {
                if !noctur.core_has_tun().await && noctur.tun_check.is_latest(&ticket) {
                    noctur.switch_tun_off(TunProblem::NotPermitted).await;
                }
            });
        }
    }

    /// Whether the core says that its TUN runs. It prints its line a moment before it takes the TUN out of its
    /// state, so a yes is asked for twice.
    async fn core_has_tun(&self) -> bool {
        let says_so = async || self.api.config().await.is_ok_and(|config| config.tun.enable == Some(true));
        if !says_so().await {
            return false;
        }
        tokio::time::sleep(self.limits.api_pause).await;
        says_so().await
    }

    /// Call once the core has applied the config of the start or reload the ticket is for.
    pub(crate) async fn check_tun(self: &Arc<Self>, ticket: Ticket) {
        if !self.tun_is_missing(&ticket).await {
            return;
        }
        tokio::time::sleep(self.limits.tun_retry).await;
        if !self.tun_is_missing(&ticket).await {
            return;
        }
        // Written anew, so that the core reads the config Noctur made and nothing that was put in its place.
        let _ = self.generate();
        // The core's state afterwards is the answer, not the result of this request.
        let _ = self.api.apply_config(&self.config_file()).await;
        if self.tun_is_missing(&ticket).await {
            let reason = self.tun_check.reason.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let problem =
                if is_not_permitted(&reason) { TunProblem::NotPermitted } else { TunProblem::Failed(reason) };
            self.switch_tun_off(problem).await;
        }
    }

    /// The core was given a config with the TUN on and says it is off. Read anew each time, since a
    /// Disconnect during the wait changes the config. A core that does not answer says nothing.
    async fn tun_is_missing(&self, ticket: &Ticket) -> bool {
        let wanted = self.generated().is_some_and(|generated| generated.tun());
        wanted
            && self.api.config().await.is_ok_and(|config| config.tun.enable == Some(false))
            && self.tun_check.is_latest(ticket)
            && !self.is_shutting_down()
    }

    async fn switch_tun_off(self: &Arc<Self>, problem: TunProblem) {
        let off: Map = [("tun", [("enable", false)].into_iter().collect::<Map>())].into_iter().collect();
        if let Err(e) = self.apply_without_tun(&off).await {
            self.log.note("Manager", &format!("switching the TUN off failed: {e}"));
        }
        self.note_connection();
        self.emit(Event::TunSwitchedOff(problem));
    }

    /// The change of settings reaches only the TUN; the other ports close with the config. That asks for no TUN,
    /// so nothing is checked again.
    async fn apply_without_tun(self: &Arc<Self>, off: &Map) -> Result<(), Error> {
        self.change_core_settings(off).await?;
        self.apply_generated().await
    }

    /// Has the core take over the config made last, for a method that was switched off by itself.
    pub(crate) async fn apply_generated(&self) -> Result<(), Error> {
        // The core can still be starting when it prints why the TUN failed.
        self.wait_for_api().await?;
        self.api.apply_config(&self.config_file()).await?;
        if let Some(generated) = self.generated() {
            // The config itself holds the level the core starts with.
            self.apply_log_level(generated.log_level).await;
        }
        Ok(())
    }
}
