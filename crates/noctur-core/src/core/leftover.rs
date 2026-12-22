//! Cores of an earlier run. When Noctur is killed, its core can keep running, with the TUN on and its
//! socket taken.

use std::path::{Path, PathBuf};

use super::process::{Signal, send_signal};
use crate::api::CoreApi;
use crate::error::Error;
use crate::noctur::Noctur;

/// Refuses to go on while Noctur 1.5 runs its core: both would write the same settings.
pub(crate) async fn check_older_version(endpoints: &[PathBuf]) -> Result<(), Error> {
    for endpoint in endpoints {
        if CoreApi::new(endpoint)?.version().await.is_ok() {
            return Err(Error::OlderVersionRuns);
        }
    }
    Ok(())
}

impl Noctur {
    /// Stops a core that answers on Noctur's own socket. Nothing else can be there: the socket's folder
    /// belongs to this data folder.
    pub(crate) async fn stop_leftover_core(&self) {
        let endpoint = self.paths.core_endpoint();
        let Some(process) = process_behind(endpoint) else { return };
        self.log.note("Manager", &format!("Stopping core {process} of an earlier run"));
        let limits = self.limits.stop;
        let start = tokio::time::Instant::now();
        send_signal(process, Signal::Interrupt);
        let mut killed = false;
        while process_behind(endpoint) == Some(process) && start.elapsed() < limits.give_up {
            if !killed && start.elapsed() >= limits.terminate {
                send_signal(process, Signal::Kill);
                killed = true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }
}

/// The process that listens on a socket.
#[cfg(target_os = "macos")]
fn process_behind(endpoint: &Path) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let connection = std::os::unix::net::UnixStream::connect(endpoint).ok()?;
    let mut process: libc::pid_t = 0;
    let mut size = size_of::<libc::pid_t>() as libc::socklen_t;
    // SAFETY: the buffer and its size match what LOCAL_PEERPID writes.
    let result = unsafe {
        libc::getsockopt(
            connection.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            (&raw mut process).cast(),
            &raw mut size,
        )
    };
    (result == 0).then(|| u32::try_from(process).ok()).flatten().filter(|id| *id > 0)
}

#[cfg(windows)]
fn process_behind(endpoint: &Path) -> Option<u32> {
    use std::os::windows::io::AsRawHandle;
    let pipe = std::fs::OpenOptions::new().read(true).write(true).open(endpoint).ok()?;
    let mut process = 0_u32;
    // SAFETY: the handle is open for the whole call and the pointer is valid.
    let found = unsafe {
        windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId(pipe.as_raw_handle(), &raw mut process)
    };
    (found != 0 && process > 0).then_some(process)
}

#[cfg(target_os = "linux")]
fn process_behind(endpoint: &Path) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let connection = std::os::unix::net::UnixStream::connect(endpoint).ok()?;
    let mut peer = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the buffer and its size match what SO_PEERCRED writes.
    let result = unsafe {
        libc::getsockopt(
            connection.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut peer).cast(),
            &raw mut size,
        )
    };
    (result == 0).then(|| u32::try_from(peer.pid).ok()).flatten().filter(|id| *id > 0)
}
