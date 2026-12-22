//! Whether the core has the TUN it was asked for.
//!
//! A TUN that cannot start does not stop the core: it prints a line, sets its own `tun.enable` to false
//! and keeps running, so Noctur would show Connected while traffic goes out directly. The running config
//! is therefore read after every start and reload with the TUN on. When the TUN is off there, the config
//! is applied once more after a moment; a TUN that is still off is switched off in Noctur too, with the
//! core's reason.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::error::Error;
use crate::event::{Event, TunProblem};
use crate::noctur::Noctur;
use crate::yaml::Map;

const TUN_ERROR: &str = "Start TUN listening error: ";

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

    fn is_latest(&self, ticket: &Ticket) -> bool {
        self.latest.load(Ordering::SeqCst) == ticket.0
    }
}

impl Noctur {
    /// Reads a line of the core's log for the reason a TUN did not start.
    pub(super) fn read_tun_line(self: &Arc<Self>, line: &str) {
        let Some((_, reason)) = line.split_once(TUN_ERROR) else { return };
        let reason = reason.trim_end().trim_end_matches('"');
        *self.tun_check.reason.lock().unwrap_or_else(PoisonError::into_inner) = reason.to_owned();
        // Every start and reload waits for its providers when this line comes, so the problem is
        // reported here, once.
        if is_not_permitted(reason) && self.providers.end_all(&Error::TunNotPermitted) {
            let noctur = self.clone();
            tokio::spawn(async move { noctur.switch_tun_off(TunProblem::NotPermitted).await });
        }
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
        if let Err(e) = self.change_core_settings(&off).await {
            self.log.note("Manager", &format!("switching the TUN off failed: {e}"));
        }
        self.note_connection();
        self.emit(Event::TunSwitchedOff(problem));
    }
}
