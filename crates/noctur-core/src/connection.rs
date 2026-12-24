//! Connecting, disconnecting and changing the method, from any place in the app. These go through one
//! queue, so two requests never mix their steps. A Disconnect made while a change of method runs wins: the
//! change does not switch the new method on any more.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::Mutex;

use crate::error::Error;
use crate::noctur::Noctur;
use crate::settings::app::Method;
use crate::yaml::Map;

#[derive(Default)]
pub struct Connection {
    queue: Mutex<()>,
    /// Counts Disconnects at the moment they are asked for, before their turn in the queue.
    disconnects: AtomicU64,
}

impl Connection {
    fn disconnects(&self) -> u64 {
        self.disconnects.load(Ordering::SeqCst)
    }
}

fn patch(text: &str) -> Map {
    crate::yaml::parse_map(text).unwrap_or_default()
}

impl Noctur {
    /// Connects through the chosen method.
    pub async fn connect(self: &Arc<Self>) -> Result<(), Error> {
        self.switch(self.app_settings().method(), true).await
    }

    /// Switches off whatever is on.
    pub async fn disconnect(self: &Arc<Self>) -> Result<(), Error> {
        self.connection.disconnects.fetch_add(1, Ordering::SeqCst);
        let _turn = self.connection.queue.lock().await;
        let had_tun = self.core_settings().tun();
        let proxy = self.app_settings().proxy_mode();
        // With both on, the second step reloads for both. It is taken also when the first one fails.
        let mut result = Ok(());
        if had_tun {
            result = self.set_method(Method::Tun, false, !proxy).await;
        }
        if proxy {
            result = result.and(self.set_method(Method::SysProxy, false, true).await);
        }
        self.end_refused_tun(had_tun, &result).await;
        self.note_connection();
        result
    }

    /// The core keeps its old config, with the TUN on, when it refuses the one without it or none can be made
    /// from the profile. The TUN goes off by itself then, without anything of the profile, and with the core
    /// when the core does not do that either: Noctur shows Disconnected, so no traffic may go on through it.
    async fn end_refused_tun(self: &Arc<Self>, had_tun: bool, result: &Result<(), Error>) {
        if had_tun && result.is_err() && !self.core_settings().tun() && self.core_is_running() {
            let off = serde_json::json!({"tun": {"enable": false}});
            if self.api.patch_config(off).await.is_err() {
                self.stop_core().await;
                self.proxy_follows_core(false).await;
            }
        }
    }

    /// Switches one method by itself, as Settings and shortcuts do. A method that does not come on is off
    /// afterwards, so Noctur does not show a connection that is not there.
    pub async fn switch(self: &Arc<Self>, method: Method, on: bool) -> Result<(), Error> {
        if !on {
            self.connection.disconnects.fetch_add(1, Ordering::SeqCst);
        }
        let _turn = self.connection.queue.lock().await;
        let had_tun = self.core_settings().tun();
        let mut result = if on { self.method_works(method) } else { Ok(()) };
        if result.is_ok() {
            result = self.set_method(method, on, true).await;
            if on && result.is_err() {
                let _ = self.set_method(method, false, true).await;
            }
        }
        self.end_refused_tun(had_tun || method == Method::Tun, &result).await;
        self.note_connection();
        result
    }

    /// Saves the method Connect uses. While connected the running method is swapped; when the new one
    /// fails, the old one comes back. A method that cannot work is refused before anything changes.
    pub async fn change_method(self: &Arc<Self>, to: Method) -> Result<(), Error> {
        let seen = self.connection.disconnects();
        let _turn = self.connection.queue.lock().await;
        let had_tun = self.core_settings().tun();
        let result = self.swap_method(to, seen).await;
        self.end_refused_tun(had_tun || to == Method::Tun, &result).await;
        self.note_connection();
        result
    }

    async fn swap_method(self: &Arc<Self>, to: Method, seen: u64) -> Result<(), Error> {
        let still_wanted = || self.connection.disconnects() == seen;
        let from = self.app_settings().method();
        if from == to {
            return Ok(());
        }
        let on = match from {
            Method::Tun => self.core_settings().tun(),
            Method::SysProxy => self.app_settings().proxy_mode(),
        };
        let connected = on && self.core_is_running();
        if on && !connected {
            // Shown as disconnected, since no core runs: only the choice is saved, and nothing starts.
            self.set_method(from, false, false).await?;
        }
        if connected && still_wanted() {
            self.method_works(to)?;
            // The reload comes with the next step: the new method, the old one coming back, or a reload
            // by itself after a Disconnect.
            self.set_method(from, false, false).await?;
            if !still_wanted() {
                self.reload_or_start().await?;
            } else {
                let switched = self.set_method(to, true, true).await;
                // The core could not start the TUN, so it was switched off again (core/tun_check.rs).
                let no_tun = to == Method::Tun && !self.core_settings().tun();
                if switched.is_err() || no_tun {
                    if still_wanted() {
                        let _ = self.set_method(to, false, false).await;
                        self.set_method(from, true, true).await?;
                    }
                    return switched;
                }
            }
        }
        self.change_app_settings(&[("mainSwitchMode", to.name())].into_iter().collect())
    }

    /// System Proxy needs the proxy port; with none, nothing would listen where the system points.
    fn method_works(&self, method: Method) -> Result<(), Error> {
        let proxy = self.app_settings().sys_proxy();
        let needs_port = method == Method::SysProxy && proxy.enable && proxy.needs_port();
        if needs_port && self.mixed_port()? == 0 { Err(Error::NoProxyPort) } else { Ok(()) }
    }

    /// Switches one method. Each change ends with the core reloading its config, which depends on both:
    /// which ports are open and, on macOS, the DNS servers. With `reload` false a step that switches
    /// something off leaves that to the step after it.
    async fn set_method(self: &Arc<Self>, method: Method, on: bool, reload: bool) -> Result<(), Error> {
        let writes = self.app_settings().sys_proxy().enable;
        match (method, on) {
            (Method::Tun, true) => {
                self.change_core_settings(&patch("tun: {enable: true}\ndns: {enable: true}")).await?;
                self.reload_or_start().await
            }
            (Method::Tun, false) => {
                self.change_core_settings(&patch("tun: {enable: false}")).await?;
                if reload { self.reload_or_start().await } else { Ok(()) }
            }
            (Method::SysProxy, true) => {
                // The port opens with the reload, before the system points at it.
                self.change_app_settings(&patch("proxyMode: true"))?;
                self.reload_or_start().await?;
                if writes { self.set_system_proxy(true).await } else { self.proxy_port_is_open().await }
            }
            (Method::SysProxy, false) => {
                // Saved first, so that a core that comes up meanwhile does not point the system here again.
                self.change_app_settings(&patch("proxyMode: false"))?;
                let cleared = if writes { self.set_system_proxy(false).await } else { Ok(()) };
                if reload {
                    self.reload_or_start().await?;
                }
                cleared
            }
        }
    }

    /// Reloads the config, or starts the core when there is none, after too many crashes for example.
    async fn reload_or_start(self: &Arc<Self>) -> Result<(), Error> {
        if self.core_is_running() { self.reload_config().await } else { self.restart_core().await }
    }
}
