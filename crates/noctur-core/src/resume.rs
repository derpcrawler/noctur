//! After the computer woke from sleep, and while it has no network.
//!
//! Sleep can leave the core running but no longer routing: the TUN's DNS stops answering, connections to
//! the server are dead, and macOS can drop the system proxy.

use std::sync::Arc;
use std::sync::Weak;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::error::Error;
use crate::noctur::Noctur;
use crate::platform::network::is_online;

impl Noctur {
    /// Call when the computer has woken up.
    pub async fn woke_up(self: &Arc<Self>) {
        if self.recovering.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Err(e) = self.recover().await {
            self.log.note("Wake", &format!("recovery failed: {e}"));
        }
        self.recovering.store(false, Ordering::SeqCst);
    }

    async fn recover(self: &Arc<Self>) -> Result<(), Error> {
        // Right after the wake the network is still coming up, and every check would fail.
        tokio::time::sleep(self.limits.wake_pause).await;
        let online = async {
            while !is_online(&(self.interfaces)(), &[]) {
                tokio::time::sleep(self.limits.wake_pause / 3).await;
            }
        };
        let _ = tokio::time::timeout(self.limits.wake_network, online).await;
        // A core that does not run was stopped on purpose, so there is nothing to recover.
        if self.is_shutting_down() || !self.core_is_running() {
            return Ok(());
        }

        // Read before anything is awaited: a later Disconnect is newer than this recovery.
        let requests = self.sysproxy.requests();
        let writes = self.writes_system_proxy();
        if self.api.version().await.is_err() {
            self.log.note("Wake", "the core does not answer, restarting it");
            self.restart_core().await?;
        } else if self.core_settings().tun() || self.app_settings().proxy_mode() {
            // The core builds its DNS and TUN anew and closes the dead connections.
            self.reload_config().await?;
        }
        if writes && self.sysproxy.requests() == requests {
            self.set_system_proxy(true).await?;
        }
        Ok(())
    }
}

/// Stops the core while the computer has no network and starts it when there is one again, when the user
/// asked for that in Settings (`networkDetection`).
pub async fn watch_network(noctur: Weak<Noctur>) {
    let mut stopped = false;
    loop {
        let Some(pause) = noctur.upgrade().map(|noctur| {
            noctur
                .limits
                .network_check
                .unwrap_or_else(|| Duration::from_secs(noctur.app_settings().network_detection_seconds()))
        }) else {
            return;
        };
        tokio::time::sleep(pause).await;
        let Some(noctur) = noctur.upgrade().filter(|noctur| !noctur.is_shutting_down()) else { return };
        let app = noctur.app_settings();
        let online = is_online(&(noctur.interfaces)(), &app.network_detection_bypass());
        if app.network_detection() && !online && !stopped {
            noctur.log.note("Network", "no network, stopping the core");
            if noctur.writes_system_proxy() {
                noctur.system_proxy_in_background(false);
            }
            noctur.stop_core().await;
            stopped = true;
        } else if stopped && (online || !app.network_detection()) {
            noctur.log.note("Network", "the network is back, starting the core");
            match noctur.restart_core().await {
                Ok(()) => {
                    stopped = false;
                    if noctur.writes_system_proxy() {
                        noctur.system_proxy_in_background(true);
                    }
                }
                // Tried again at the next look.
                Err(e) => noctur.log.note("Network", &format!("starting the core failed: {e}")),
            }
        }
    }
}
