//! Cores of an earlier run. When Noctur is killed, its core can keep running, with the TUN on and its
//! socket taken.

use std::path::{Path, PathBuf};

use super::process::{Signal, send_signal};
use crate::api::CoreApi;
use crate::error::Error;
use crate::limits::StopLimits;
use crate::noctur::Noctur;
use crate::platform::protected::Account;

/// Refuses to go on while Noctur 1.5 runs its core: both would write the same settings. The places of its
/// sockets are open to every account, so an answer counts only when it is this user's or the system's, and
/// comes from Noctur or a core. A program that cannot be looked at, as one of the system's, is believed.
///
/// A core that 1.5 left behind is stopped: when the desktop session ends on Linux, 1.5 goes and its core stays, and
/// there would be no Noctur to quit.
pub(crate) async fn check_older_version(endpoints: &[PathBuf], limits: StopLimits) -> Result<(), Error> {
    for endpoint in endpoints {
        let Some(listener) = listener(endpoint) else { continue };
        if listener.account == Account::Other || !listener.program.as_deref().is_none_or(can_be_noctur) {
            continue;
        }
        if CoreApi::new(endpoint)?.version().await.is_err() {
            continue;
        }
        if !is_left_behind(listener.process) || !stop(endpoint, listener.process, limits).await {
            return Err(Error::OlderVersionRuns);
        }
    }
    Ok(())
}

/// Whether the program that started this one has ended: the system's first process, or the user's systemd, is its
/// parent then. Windows keeps no such trace, and there 1.6's installer ends 1.5's core.
fn is_left_behind(process: u32) -> bool {
    match parent(process) {
        Some(1) => true,
        #[cfg(target_os = "linux")]
        Some(parent) => {
            std::fs::read_to_string(format!("/proc/{parent}/comm")).is_ok_and(|name| name.trim() == "systemd")
        }
        _ => false,
    }
}

#[cfg(target_os = "linux")]
fn parent(process: u32) -> Option<u32> {
    let status = std::fs::read_to_string(format!("/proc/{process}/status")).ok()?;
    status.lines().find_map(|line| line.strip_prefix("PPid:"))?.trim().parse().ok()
}

/// The short form: unlike the long one, macOS gives it for root's processes too, as the core is.
#[cfg(target_os = "macos")]
fn parent(process: u32) -> Option<u32> {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdshortinfo>::zeroed();
    let size = size_of::<libc::proc_bsdshortinfo>() as libc::c_int;
    let process = process.try_into().ok()?;
    // SAFETY: the buffer is of the size given, and all its fields are numbers, for which zeros are valid.
    unsafe {
        let form = libc::PROC_PIDT_SHORTBSDINFO;
        let written = libc::proc_pidinfo(process, form, 0, info.as_mut_ptr().cast(), size);
        (written == size).then(|| info.assume_init().pbsi_ppid)
    }
}

#[cfg(windows)]
fn parent(_process: u32) -> Option<u32> {
    None
}

/// Stops the process that listens at this place, first kindly. False when it still listens in the end.
async fn stop(endpoint: &Path, process: u32, limits: StopLimits) -> bool {
    let start = tokio::time::Instant::now();
    send_signal(process, Signal::Interrupt);
    let mut killed = false;
    while listener(endpoint).is_some_and(|now| now.process == process) {
        if start.elapsed() >= limits.give_up {
            return false;
        }
        if !killed && start.elapsed() >= limits.terminate {
            send_signal(process, Signal::Kill);
            killed = true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    true
}

fn can_be_noctur(program: &Path) -> bool {
    let name = program.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    ["noctur", "mihomo", "clash"].iter().any(|part| name.contains(part))
}

impl Noctur {
    /// Stops a core that answers on Noctur's own socket.
    pub(crate) async fn stop_leftover_core(&self) {
        self.stop_core_at(self.paths.core_endpoint()).await;
        #[cfg(windows)]
        self.stop_core_at(&self.paths.shared_pipes().0).await;
    }

    async fn stop_core_at(&self, endpoint: &Path) {
        let Some(found) = listener(endpoint) else { return };
        let process = found.process;
        if !self.is_own_core(&found) {
            let program = found.program.unwrap_or_default();
            let what =
                format!("Process {process} ({}) has the core's pipe and is no core", program.display());
            self.log.note("Manager", &what);
            return;
        }
        self.log.note("Manager", &format!("Stopping core {process} of an earlier run"));
        stop(endpoint, process, self.limits.stop).await;
    }

    /// Nothing else can be there: the socket's folder belongs to this data folder.
    #[cfg(unix)]
    fn is_own_core(&self, _found: &Listener) -> bool {
        true
    }

    /// Any program can take the name of a pipe, and have Windows give the number of another process for it. So
    /// only a process of this user counts whose program is one that Noctur starts.
    #[cfg(windows)]
    fn is_own_core(&self, found: &Listener) -> bool {
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.into());
        let Some(program) = found.program.as_deref().map(real) else { return false };
        let chosen = self.app_settings().system_core().map(PathBuf::from);
        let downloaded = real(&self.paths.locations().downloaded_cores);
        found.account == Account::Own
            && (program == real(&self.paths.built_in_core())
                || program.parent() == Some(&downloaded)
                || chosen.is_some_and(|core| program == real(&core)))
    }
}

/// The process that listens on a socket.
struct Listener {
    process: u32,
    account: Account,
    /// None when the system does not tell.
    program: Option<PathBuf>,
    /// Keeps the number from going to another process once this one has ended.
    #[cfg(windows)]
    _open: Option<std::os::windows::io::OwnedHandle>,
}

#[cfg(unix)]
fn account(user: libc::uid_t) -> Account {
    // SAFETY: geteuid has no arguments and cannot fail.
    if user == unsafe { libc::geteuid() } {
        Account::Own
    } else if user == 0 {
        Account::System
    } else {
        Account::Other
    }
}

#[cfg(target_os = "macos")]
fn listener(endpoint: &Path) -> Option<Listener> {
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    let connection = std::os::unix::net::UnixStream::connect(endpoint).ok()?;
    let mut process: libc::pid_t = 0;
    let mut size = size_of::<libc::pid_t>() as libc::socklen_t;
    let (mut user, mut group) = (0, 0);
    let mut program = [0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the socket is open for the whole block, and each buffer is of the size its call may write.
    let length = unsafe {
        let named = libc::getsockopt(
            connection.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            (&raw mut process).cast(),
            &raw mut size,
        );
        if named != 0 || process <= 0 {
            return None;
        }
        if libc::getpeereid(connection.as_raw_fd(), &raw mut user, &raw mut group) != 0 {
            return None;
        }
        libc::proc_pidpath(process, program.as_mut_ptr().cast(), program.len() as u32)
    };
    let program = usize::try_from(length).ok().filter(|length| *length > 0).map(|length| &program[..length]);
    Some(Listener {
        process: u32::try_from(process).ok()?,
        account: account(user),
        program: program.map(|path| std::ffi::OsStr::from_bytes(path).into()),
    })
}

#[cfg(target_os = "linux")]
fn listener(endpoint: &Path) -> Option<Listener> {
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
    let process = u32::try_from(peer.pid).ok().filter(|id| result == 0 && *id > 0)?;
    let program = std::fs::read_link(format!("/proc/{process}/exe")).ok();
    Some(Listener { process, account: account(peer.uid), program })
}

#[cfg(windows)]
fn listener(endpoint: &Path) -> Option<Listener> {
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::ERROR_PIPE_BUSY;
    use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
    use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    use crate::platform::protected::{account, owner_of, user_of};

    // Whoever listens learns who asks, and cannot act in their name.
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION);
    let mut attempts = 0;
    let pipe = loop {
        match options.open(endpoint) {
            Ok(pipe) => break pipe,
            // Between one connection and the next a pipe has no free place for a moment.
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && attempts < 10 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    };
    let mut process = 0_u32;
    // SAFETY: the pipe is open for the whole call and the pointer is valid. OpenProcess gives a handle of this
    // program's own, or null.
    let open = unsafe {
        if GetNamedPipeServerProcessId(pipe.as_raw_handle(), &raw mut process) == 0 || process == 0 {
            return None;
        }
        let open = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        (!open.is_null()).then(|| OwnedHandle::from_raw_handle(open))
    };
    let program = open.as_ref().and_then(|open| {
        let mut path = vec![0_u16; 32 * 1024];
        let mut length = path.len() as u32;
        // SAFETY: the handle is open for the whole call, and the buffer is given with its size.
        let read = unsafe {
            QueryFullProcessImageNameW(open.as_raw_handle(), 0, path.as_mut_ptr(), &raw mut length)
        };
        (read != 0).then(|| std::ffi::OsString::from_wide(&path[..length as usize]).into())
    });
    // Without administrator rights Windows does not tell who runs a process that has them, but who owns its pipe.
    let user =
        open.as_ref().and_then(|open| user_of(open.as_handle())).or_else(|| owner_of(pipe.as_handle()));
    let account = user.map_or(Account::Other, |id| account(&id));
    Some(Listener { process, account, program, _open: open })
}
