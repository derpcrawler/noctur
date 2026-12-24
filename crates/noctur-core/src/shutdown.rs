//! Quitting. The system proxy is switched off and the core stopped at the same time, so the system is not
//! left with a proxy that no longer runs. A step that hangs cannot keep the app alive: after a time limit
//! the core is killed and the shutdown ends.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::error::Error;
use crate::noctur::Noctur;

impl Noctur {
    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }

    /// "Reset": ends everything and deletes the data folder. The caller exits, or opens the app again.
    pub async fn erase(self: &Arc<Self>) -> Result<(), Error> {
        self.shut_down().await;
        Ok(std::fs::remove_dir_all(self.paths.data())?)
    }

    /// Ends everything; the app exits after this. Nothing can be started any more. A second call waits for
    /// the first one, so Quit and the system's shutdown can meet.
    pub async fn shut_down(self: &Arc<Self>) {
        self.shutting_down.store(true, Ordering::SeqCst);
        self.shutdown
            .get_or_init(|| async {
                let proxy = async {
                    while let Err(e) = self.set_system_proxy(false).await {
                        self.log.note("Shutdown", &format!("switching the system proxy off failed: {e}"));
                        // At the end of a Linux session the desktop's settings are away for a moment.
                        if !cfg!(target_os = "linux") {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(300)).await;
                    }
                };
                let steps = async { tokio::join!(proxy, self.supervisor.stop_core()) };
                if tokio::time::timeout(self.limits.shutdown, steps).await.is_err() {
                    self.log.note("Shutdown", &format!("not finished after {:?}", self.limits.shutdown));
                }
                self.supervisor.kill_core();
                let _ = tokio::time::timeout(self.limits.kill, self.supervisor.stopped()).await;
                self.delays.save();
                self.addresses.save();
            })
            .await;
    }
}
