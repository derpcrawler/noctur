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
        let proxy = self.app_settings().proxy_mode();
        let result = async {
            // With both on, the second step reloads for both.
            if self.core_settings().tun() {
                self.set_method(Method::Tun, false, !proxy).await?;
            }
            if proxy {
                self.set_method(Method::SysProxy, false, true).await?;
            }
            Ok(())
        }
        .await;
        self.note_connection();
        result
    }

    /// Switches one method by itself, as Settings and shortcuts do. A method that does not come on is off
    /// afterwards, so Noctur does not show a connection that is not there.
    pub async fn switch(self: &Arc<Self>, method: Method, on: bool) -> Result<(), Error> {
        if !on {
            self.connection.disconnects.fetch_add(1, Ordering::SeqCst);
        }
        let _turn = self.connection.queue.lock().await;
        let mut result = if on { self.method_works(method) } else { Ok(()) };
        if result.is_ok() {
            result = self.set_method(method, on, true).await;
            if on && result.is_err() {
                let _ = self.set_method(method, false, true).await;
            }
        }
        self.note_connection();
        result
    }

    /// Saves the method Connect uses. While connected the running method is swapped; when the new one
    /// fails, the old one comes back. A method that cannot work is refused before anything changes.
    pub async fn change_method(self: &Arc<Self>, to: Method) -> Result<(), Error> {
        let seen = self.connection.disconnects();
        let _turn = self.connection.queue.lock().await;
        let result = self.swap_method(to, seen).await;
        self.note_connection();
        result
    }

    async fn swap_method(self: &Arc<Self>, to: Method, seen: u64) -> Result<(), Error> {
        let still_wanted = || self.connection.disconnects() == seen;
        let from = self.app_settings().method();
        if from == to {
            return Ok(());
        }
        let connected = match from {
            Method::Tun => self.core_settings().tun(),
            Method::SysProxy => self.app_settings().proxy_mode(),
        };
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
                if writes { self.set_system_proxy(true).await } else { Ok(()) }
            }
            (Method::SysProxy, false) => {
                let cleared = if writes { self.set_system_proxy(false).await } else { Ok(()) };
                self.change_app_settings(&patch("proxyMode: false"))?;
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
