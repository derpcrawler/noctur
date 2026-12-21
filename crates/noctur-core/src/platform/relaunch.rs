//! Opening the app again. The new copy is told which process to wait for; without that it would find the
//! old copy still running, hand over to it and quit, and nothing would be left.

use std::time::{Duration, Instant};

use crate::error::Error;
use crate::noctur::Noctur;
use crate::run::Command;

/// The argument that names the process to wait for.
pub const AFTER_PROCESS: &str = "--noctur-after-pid";

pub(super) fn after_this_process() -> String {
    format!("{AFTER_PROCESS}={}", std::process::id())
}

/// Call first thing at start, before `Instance::claim`: waits for the copy that opened this one to exit.
/// False when it still runs after `limit`.
pub fn wait_for_previous(args: impl IntoIterator<Item = String>, limit: Duration) -> bool {
    process_to_wait_for(args).is_none_or(|process| wait_for_exit(process, limit))
}

fn process_to_wait_for(args: impl IntoIterator<Item = String>) -> Option<u32> {
    let number =
        args.into_iter().find_map(|arg| arg.strip_prefix(AFTER_PROCESS)?.strip_prefix('=')?.parse().ok());
    number.filter(|process| *process > 0)
}

fn wait_for_exit(process: u32, limit: Duration) -> bool {
    let start = Instant::now();
    while is_running(process) {
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

#[cfg(unix)]
fn is_running(process: u32) -> bool {
    let Ok(process) = libc::pid_t::try_from(process) else { return false };
    // SAFETY: signal 0 only asks whether the process exists.
    let exists = unsafe { libc::kill(process, 0) } == 0;
    exists || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(windows)]
fn is_running(process: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    // SAFETY: the handle is checked before use and closed after it.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, process);
        if handle.is_null() {
            return false;
        }
        let state = WaitForSingleObject(handle, 0);
        CloseHandle(handle);
        state == WAIT_TIMEOUT
    }
}

impl Noctur {
    /// Opens a new copy that waits for this one to exit. The caller shuts down and exits after an Ok.
    pub fn open_again(&self) -> Result<(), Error> {
        let wait = after_this_process();
        let command = if cfg!(target_os = "macos") {
            Command::new("/usr/bin/open", ["-n", &self.bundle_path(), "--args", &wait])
        } else {
            Command::new(&self.paths.locations().executable, [wait])
        };
        Ok(self.runner.start(command)?)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    // Guards against a new copy that does not wait, or waits forever.
    #[test]
    fn a_new_copy_waits_for_the_old_one() {
        // Started through a shell that exits, so the process is not a child of this test: an ended child
        // counts as running until its parent has read its exit.
        let sleep = |seconds: &str| {
            let script = format!("/bin/sleep {seconds} >/dev/null 2>&1 & echo $!");
            let output = std::process::Command::new("/bin/sh").args(["-c", &script]).output().unwrap();
            String::from_utf8(output.stdout).unwrap().trim().to_owned()
        };
        let args = |process: &str| ["Noctur".to_owned(), format!("{AFTER_PROCESS}={process}")];
        let start = Instant::now();
        assert!(wait_for_previous(args(&sleep("0.4")), Duration::from_secs(5)));
        assert!(start.elapsed() >= Duration::from_millis(300));
        assert!(!wait_for_previous(args(&sleep("2")), Duration::from_millis(200)));
        assert!(wait_for_previous(["Noctur".to_owned()], Duration::ZERO));
        assert_eq!(process_to_wait_for(args("0")), None);
    }
}
