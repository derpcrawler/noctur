//! The system's proxy settings.
//!
//! Changes run one at a time in the order they were asked for, so a quick off and on cannot end the wrong
//! way round. Switching on waits for a network; switching off never does, since the app may be quitting.
//! Only settings that point at Noctur are switched off: a company's proxy or another app's stays.

#[cfg(target_os = "macos")]
mod macos;
pub mod pac;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    use super::{Error, Noctur, Ours, Target};

    pub(super) async fn set(_: &Noctur, _: &Target) -> Result<(), Error> {
        Err(Error::File("no system proxy on this system".into()))
    }

    pub(super) async fn clear(_: &Noctur, _: &Ours) -> Result<(), Error> {
        Ok(())
    }
}

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::error::Error;
use crate::files::{remove_if_present, write_private};
use crate::noctur::Noctur;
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
}

#[derive(Default)]
struct State {
    set: Option<Target>,
    pac: Option<PacServer>,
}

impl SysProxy {
    /// Changes with every request. Work that waited for something else compares it, so that a newer
    /// request of the user wins.
    pub(crate) fn requests(&self) -> u64 {
        self.asked.load(Ordering::SeqCst)
    }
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
        let request = self.sysproxy.asked.fetch_add(1, Ordering::SeqCst) + 1;
        let mut state = self.sysproxy.state.lock().await;
        if !on {
            return self.clear_system_proxy(&mut state).await;
        }
        if self.is_shutting_down() {
            // Once a shutdown began, the proxy only goes off.
            return Ok(());
        }
        if is_online(&(self.interfaces)(), &[]) {
            return self.point_system_here(&mut state).await;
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

    /// Brings the system proxy in line with the settings, after the user changed its host, its list of
    /// exceptions or its script.
    pub async fn refresh_system_proxy(self: &Arc<Self>) -> Result<(), Error> {
        self.set_system_proxy(self.writes_system_proxy()).await
    }

    /// The same for callers with nobody to report an error to.
    pub(crate) fn system_proxy_in_background(self: &Arc<Self>, on: bool) {
        let noctur = self.clone();
        tokio::spawn(async move {
            if let Err(e) = noctur.set_system_proxy(on).await {
                noctur.log.note(
                    "System proxy",
                    &format!("switching it {} failed: {e}", if on { "on" } else { "off" }),
                );
            }
        });
    }

    /// Sets the system proxy again when the port it points at has moved, after a change of the profile or
    /// the settings.
    pub(crate) async fn follow_port(self: &Arc<Self>) {
        let wanted = self.generated().map(|generated| generated.mixed_port());
        let state = self.sysproxy.state.lock().await;
        let moved = match &state.set {
            Some(Target::Proxy { port, .. }) => wanted.is_some_and(|wanted| wanted != *port),
            // The script names the port, so it is served anew.
            Some(Target::Pac { .. }) => {
                wanted.is_some_and(|wanted| state.pac.as_ref().is_some_and(|pac| pac.proxy_port != wanted))
            }
            None => false,
        };
        drop(state);
        if moved && self.writes_system_proxy() {
            self.system_proxy_in_background(true);
        }
    }

    /// True when no change of the system proxy is running or waiting.
    pub fn system_proxy_idle(&self) -> bool {
        self.sysproxy.requests() > 0 && self.sysproxy.state.try_lock().is_ok()
    }

    /// System Proxy is on and is meant to change the system's settings, not only to open the port.
    pub(crate) fn writes_system_proxy(&self) -> bool {
        let app = self.app_settings();
        app.proxy_mode() && app.sys_proxy().enable
    }

    async fn point_system_here(&self, state: &mut State) -> Result<(), Error> {
        let settings = self.app_settings().sys_proxy();
        let port = self.mixed_port()?;
        if port == 0 && settings.needs_port() {
            return Err(Error::NoProxyPort);
        }
        let SysProxySettings { kind, host, bypass, pac_script, .. } = settings;
        let target = match kind {
            ProxyKind::Manual => {
                state.pac = None;
                Target::Proxy { host, port, bypass: bypass.unwrap_or_else(default_bypass) }
            }
            ProxyKind::Auto => {
                // The old server goes first, so the new one can get the same port.
                state.pac = None;
                let server = PacServer::start(&host, pac_script.as_deref(), port).await?;
                let url = server.url();
                state.pac = Some(server);
                Target::Pac { url }
            }
        };
        // Written first: after a crash in between, the next start knows what to take back.
        let _ = serde_json::to_string(&target).map(|text| write_private(&self.proxy_note(), &text));
        state.set = Some(target.clone());
        system::set(self, &target).await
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
