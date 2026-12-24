//! The system's proxy settings.
//!
//! Changes run one at a time in the order they were asked for, so a quick off and on cannot end the wrong
//! way round. Switching on waits for a network; switching off never does, since the app may be quitting.
//! Only settings that point at Noctur are switched off: a company's proxy or another app's stays.
//!
//! The system points here only while the core says that its port is open. A core whose port another program
//! holds goes on without it, and the traffic would go to that program.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
pub mod pac;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::config::Generated;
use crate::core::core_error;
use crate::error::Error;
use crate::event::Event;
use crate::files::{remove_if_present, write_private};
use crate::noctur::{Noctur, lock};
use crate::platform::network::is_online;
use crate::settings::app::{ProxyKind, SysProxySettings};
use pac::PacServer;

/// What the system is to use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Target {
    Proxy { host: String, port: u16, bypass: Vec<String> },
    Pac { url: String },
}

/// What counts as Noctur's own setting.
#[derive(Debug, Clone)]
pub(crate) struct Ours {
    targets: Vec<Target>,
}

impl Ours {
    fn proxy(&self, host: &str, port: &str) -> bool {
        self.targets.iter().any(|target| {
            matches!(target, Target::Proxy { host: h, port: p, .. } if h == host && p.to_string() == port)
        })
    }

    fn pac(&self, url: &str) -> bool {
        self.targets.iter().any(|target| match target {
            Target::Pac { url: ours } => ours == url,
            Target::Proxy { host, .. } => pac::is_address(url, host),
        })
    }
}

#[derive(Default)]
pub struct SysProxy {
    /// Held during a change. Waiting changes get it in order.
    state: Mutex<State>,
    /// Counts the changes asked for.
    asked: AtomicU64,
    /// Why the core could not open its proxy port, or why connections to it do not reach the core. None since
    /// the core was last given a config when nothing went wrong.
    port_problem: std::sync::Mutex<Option<String>>,
}

const PORT_ERROR: &str = "Start Mixed(http+socks) server error: ";
const NOT_OURS: &str = "is answered by another program";

#[derive(Default)]
struct State {
    set: Option<Target>,
    pac: Option<PacServer>,
    /// The number of the last change that was carried out or left to a newer one.
    done: u64,
}

impl State {
    /// The core's port the system uses now, directly or through the script.
    fn port(&self) -> Option<u16> {
        match self.set.as_ref()? {
            Target::Proxy { port, .. } => Some(*port),
            Target::Pac { .. } => self.pac.as_ref().map(|pac| pac.proxy_port),
        }
    }
}

impl SysProxy {
    /// Changes with every request. Work that waited for something else compares it, so that a newer
    /// request of the user wins.
    pub(crate) fn requests(&self) -> u64 {
        self.asked.load(Ordering::SeqCst)
    }

    fn ask(&self) -> u64 {
        self.asked.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn port_problem(&self) -> Option<String> {
        lock(&self.port_problem).clone()
    }
}

/// The host the system is given. "localhost" stands for two addresses, and the core listens on this one; on
/// the other one another program could answer.
fn numeric(host: String) -> String {
    if host.eq_ignore_ascii_case("localhost") { "127.0.0.1".into() } else { host }
}

/// Hosts that are reached without the proxy.
pub fn default_bypass() -> Vec<String> {
    let mut list: Vec<String> = if cfg!(windows) {
        ["localhost", "127.*", "192.168.*", "10.*"].map(String::from).to_vec()
    } else {
        [
            "127.0.0.1/8",
            "192.168.0.0/16",
            "10.0.0.0/8",
            "172.16.0.0/12",
            "localhost",
            "*.local",
            "*.crashlytics.com",
        ]
        .map(String::from)
        .to_vec()
    };
    if cfg!(windows) {
        list.extend((16..32).map(|n| format!("172.{n}.*")));
    }
    list.push("<local>".into());
    list
}

impl Noctur {
    /// Points the system at Noctur, or takes that back.
    pub(crate) async fn set_system_proxy(self: &Arc<Self>, on: bool) -> Result<(), Error> {
        self.carry_out(self.sysproxy.ask(), on).await
    }

    /// The change with the number `request`. One that a newer change overtook while it waited does nothing.
    /// Without an open port the system does not point here afterwards.
    async fn carry_out(self: &Arc<Self>, request: u64, on: bool) -> Result<(), Error> {
        // Once a shutdown began, the proxy only goes off, and so it does when a Disconnect came while this
        // change waited, or when no core runs.
        let wanted =
            || on && !self.is_shutting_down() && self.writes_system_proxy() && self.core_is_running();
        // Asked before this change has its turn, so that a newer one does not wait for the answer.
        let port = if wanted() { Some(self.open_proxy_port(request).await) } else { None };
        let mut state = self.sysproxy.state.lock().await;
        state.done = state.done.max(request);
        if self.sysproxy.requests() != request && !self.is_shutting_down() {
            return Ok(());
        }
        let Some(port) = port.filter(|_| wanted()) else {
            return self.clear_system_proxy(&mut state).await;
        };
        let port = match port {
            Ok(port) => port,
            Err(e) => return self.give_up(&mut state, e).await,
        };
        if is_online(&(self.interfaces)(), &[]) {
            return self.point_system_here(&mut state, port).await;
        }
        let noctur = Arc::downgrade(self);
        tokio::spawn(async move {
            let Some(pause) = noctur.upgrade().map(|noctur| noctur.limits.offline_retry) else { return };
            tokio::time::sleep(pause).await;
            if let Some(noctur) = noctur.upgrade().filter(|n| n.sysproxy.requests() == request) {
                noctur.system_proxy_in_background(true);
            }
        });
        Ok(())
    }

    /// The port the core has open for the system. It opens its API first, so right after a start the port can
    /// still be missing. A core that does not answer or does not say has the port of its config.
    async fn open_proxy_port(&self, request: u64) -> Result<u16, Error> {
        // A profile that cannot be read any more changes nothing for the core that runs.
        let used = |e| self.generated().map(|generated| generated.mixed_port()).ok_or(e);
        let expected = self.mixed_port().or_else(used)?;
        if self.writes_system_proxy() && !self.app_settings().sys_proxy().needs_port() {
            return Ok(expected);
        }
        if expected == 0 {
            return Err(Error::NoProxyPort);
        }
        let start = Instant::now();
        loop {
            let open = self.api.config().await.ok().and_then(|config| config.mixed_port);
            if let Some(reason) = self.sysproxy.port_problem() {
                return Err(Error::ProxyPortClosed { port: expected, reason });
            }
            match open {
                None => return Ok(expected),
                Some(0) => {}
                Some(port) => return Ok(port),
            }
            // `carry_out` finds these itself.
            if self.sysproxy.requests() != request || !self.core_is_running() {
                return Ok(expected);
            }
            if start.elapsed() > self.limits.controller {
                return Err(Error::ProxyPortClosed { port: expected, reason: String::new() });
            }
            tokio::time::sleep(self.limits.api_pause).await;
        }
    }

    /// For a System Proxy that only opens the port: whether the core has it.
    pub(crate) async fn proxy_port_is_open(&self) -> Result<(), Error> {
        self.open_proxy_port(self.sysproxy.requests()).await.map(drop)
    }

    /// Call before the core is given a config. With Allow LAN it listens on every address, which macOS and
    /// Windows permit also while another program has the port on 127.0.0.1; that program then gets the
    /// connections made there, and the core does not know. So the port is tried before the core opens it, and
    /// what was found stays true while the core keeps the port.
    pub(crate) async fn before_port_opens(&self, generated: &Generated) {
        let known = self.sysproxy.port_problem().filter(|problem| problem.ends_with(NOT_OURS));
        let mut problem = None;
        if generated.config.truthy("allow-lan")
            && let Some(port) = generated.open_mixed_port()
        {
            // A core that does not say may have it already.
            let has_it = self.core_is_running()
                && !self
                    .api
                    .config()
                    .await
                    .is_ok_and(|config| config.mixed_port.is_some_and(|open| open != port));
            let host = numeric(self.app_settings().sys_proxy().host);
            let connect = tokio::net::TcpStream::connect((host.as_str(), port));
            // Loopback answers at once. Windows takes two seconds to say that nobody listens.
            if has_it {
                problem = known;
            } else if let Ok(Ok(_)) = tokio::time::timeout(Duration::from_millis(200), connect).await {
                // A core that is starting can have opened it in the meantime.
                let now = self.api.config().await.ok().filter(|_| self.core_is_running());
                let ours = now.is_some_and(|config| config.mixed_port == Some(port));
                problem = if ours { known } else { Some(format!("{host}:{port} {NOT_OURS}")) };
            }
        }
        *lock(&self.sysproxy.port_problem) = problem;
    }

    /// Call before a reload. Closes a port whose connections went to another program, so that it is tried anew:
    /// the program may be gone.
    pub(crate) async fn close_port_not_ours(&self) {
        if self.sysproxy.port_problem().is_some_and(|problem| problem.ends_with(NOT_OURS)) {
            let _ = self.api.patch_config(serde_json::json!({"mixed-port": 0})).await;
        }
    }

    /// Reads a line of the core's log for the reason its proxy port did not open.
    pub(crate) fn read_port_line(&self, line: &str) {
        if let Some(reason) = core_error(line, PORT_ERROR) {
            *lock(&self.sysproxy.port_problem) = Some(reason.to_owned());
        }
    }

    /// Brings the system proxy in line with the settings, after the user changed its host, its list of
    /// exceptions or its script.
    pub async fn refresh_system_proxy(self: &Arc<Self>) -> Result<(), Error> {
        if self.writes_system_proxy() {
            self.renew_system_proxy().await
        } else {
            self.set_system_proxy(false).await
        }
    }

    /// Points the system here once more, for a connection that is on already. When that is not possible the
    /// connection goes off, with an event that says why.
    pub(crate) async fn renew_system_proxy(self: &Arc<Self>) -> Result<(), Error> {
        self.renew(self.sysproxy.ask()).await
    }

    async fn renew(self: &Arc<Self>, request: u64) -> Result<(), Error> {
        let Err(e) = self.carry_out(request, true).await else { return Ok(()) };
        // The system can still point here when it refused only this change.
        if self.points_here().await || self.sysproxy.requests() != request {
            return Err(e);
        }
        self.log.note("System proxy", &format!("switched off: {e}"));
        self.change_app_settings(&[("proxyMode", false)].into_iter().collect())?;
        self.note_connection();
        self.emit(Event::SystemProxySwitchedOff(e));
        // Closes the ports when nothing else is on. A core that is still starting answers late.
        let noctur = self.clone();
        tokio::spawn(async move {
            let applied = async {
                noctur.generate()?;
                noctur.apply_generated().await
            };
            if let Err(e) = applied.await {
                noctur.log.note("System proxy", &format!("closing the ports failed: {e}"));
            }
        });
        Ok(())
    }

    /// Switches the system proxy for callers with nobody to report an error to.
    pub(crate) fn system_proxy_in_background(self: &Arc<Self>, on: bool) {
        let noctur = self.clone();
        // Numbered now, not once the task runs, so that a change asked for later is the newer one.
        let request = self.sysproxy.ask();
        tokio::spawn(async move {
            let done = if on { noctur.renew(request).await } else { noctur.carry_out(request, false).await };
            if let Err(e) = done {
                noctur.log.note(
                    "System proxy",
                    &format!("switching it {} failed: {e}", if on { "on" } else { "off" }),
                );
            }
        });
    }

    /// Looks at the system proxy again when the port it points at has moved or closed, after a change of the
    /// profile or the settings.
    pub(crate) async fn follow_port(self: &Arc<Self>) {
        let Some(used) = self.sysproxy.state.lock().await.port() else { return };
        if !self.writes_system_proxy() {
            return;
        }
        let mut open = None;
        if self.app_settings().sys_proxy().needs_port() {
            open = self.api.config().await.ok().and_then(|config| config.mixed_port);
        }
        let open = open.or_else(|| self.generated().map(|generated| generated.mixed_port()));
        if open.is_some_and(|open| open != used) || self.sysproxy.port_problem().is_some() {
            self.system_proxy_in_background(true);
        }
    }

    /// True when no change of the system proxy is running or waiting.
    pub fn system_proxy_idle(&self) -> bool {
        self.sysproxy.state.try_lock().is_ok_and(|state| state.done == self.sysproxy.requests())
    }

    /// Whether the system points here.
    pub(crate) async fn points_here(&self) -> bool {
        self.sysproxy.state.lock().await.set.is_some()
    }

    /// System Proxy is on and is meant to change the system's settings, not only to open the port.
    pub(crate) fn writes_system_proxy(&self) -> bool {
        let app = self.app_settings();
        app.proxy_mode() && app.sys_proxy().enable
    }

    async fn point_system_here(&self, state: &mut State, port: u16) -> Result<(), Error> {
        let SysProxySettings { kind, host, bypass, pac_script, .. } = self.app_settings().sys_proxy();
        let host = numeric(host);
        let target = match kind {
            ProxyKind::Manual => {
                state.pac = None;
                Target::Proxy { host, port, bypass: bypass.unwrap_or_else(default_bypass) }
            }
            ProxyKind::Auto => {
                let script = pac::script(pac_script.as_deref(), port);
                // The address stays while the script does.
                let served = state.pac.take().filter(|pac| pac.serves(&host, &script));
                let server = match served {
                    Some(server) => server,
                    None => match PacServer::start(&host, script, port).await {
                        Ok(server) => server,
                        // The system would go on asking at the address of the server that is gone.
                        Err(e) => return self.give_up(state, e.into()).await,
                    },
                };
                let url = server.url();
                state.pac = Some(server);
                Target::Pac { url }
            }
        };
        // Written first: after a crash in between, the next start knows what to take back.
        let _ = serde_json::to_string(&target).map(|text| write_private(&self.proxy_note(), &text));
        let before = state.set.replace(target.clone());
        match system::set(self, &target).await {
            // Nothing of the system pointed here, or only a part of it does now.
            Err(e) if before.is_none() => self.give_up(state, e).await,
            result => result,
        }
    }

    /// Takes the system proxy back since there is nothing to point it at, and gives `reason`.
    async fn give_up(&self, state: &mut State, reason: Error) -> Result<(), Error> {
        if let Err(e) = self.clear_system_proxy(state).await {
            self.log.note("System proxy", &format!("switching it off failed: {e}"));
        }
        Err(reason)
    }

    async fn clear_system_proxy(&self, state: &mut State) -> Result<(), Error> {
        state.pac = None;
        let set = state.set.take();
        let noted = std::fs::read_to_string(self.proxy_note()).ok();
        let noted = noted.and_then(|text| serde_json::from_str(&text).ok());
        // Without a note, after 1.5 for example, the settings say what Noctur would have set.
        let host = self.app_settings().sys_proxy().host;
        let current = Target::Proxy { host, port: self.mixed_port().unwrap_or(0), bypass: Vec::new() };
        let ours = Ours { targets: set.into_iter().chain(noted).chain([current]).collect() };
        system::clear(self, &ours).await?;
        Ok(remove_if_present(&self.proxy_note())?)
    }

    fn proxy_note(&self) -> PathBuf {
        self.paths.data().join("system-proxy.json")
    }
}
