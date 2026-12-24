//! Windows: whether a program lies where only administrators can change it. Noctur runs as administrator and so
//! does the core it starts, so a core that any program of the user can replace, or name in the settings, would
//! give that program the same rights.

use std::path::{Path, PathBuf};

/// Whose a process is, or the socket or pipe it listens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Account {
    Own,
    /// Root; on Windows the system and what administrators own.
    System,
    Other,
}

/// Whether a program is named as mihomo and the cores before it are.
pub fn is_core_name(program: &Path) -> bool {
    let name =
        program.file_name().map(|name| name.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    name.starts_with("mihomo") || name.starts_with("clash")
}

/// The core to start for one the settings name. Everywhere but on Windows it runs as the user, with at most the
/// rights its own file has.
#[cfg(not(windows))]
pub fn administrators_core(program: &Path) -> Option<PathBuf> {
    Some(program.into())
}

/// The core to start for one the settings name, without links on the way to it, so that nothing can be put in its
/// place after this check. None unless an administrator put it there and only administrators can change it, and
/// for a program that is no core: Windows' own would run what the user's programs tell them, as administrator.
#[cfg(windows)]
pub fn administrators_core(program: &Path) -> Option<PathBuf> {
    let user = match OrdinaryUser::of_this_program() {
        Ok(user) => user,
        Err(all_the_same) => return all_the_same.then(|| program.into()),
    };
    // On a disk of this computer: the rights another one reports are its own word.
    let real = program.canonicalize().ok()?;
    let real = PathBuf::from(
        real.to_str()?.strip_prefix(r"\\?\").filter(|path| path.as_bytes().get(1) == Some(&b':'))?,
    );
    (is_core_name(&real) && user.cannot_change(&real)).then_some(real)
}

/// Who may open the core's pipe, in Windows' notation (SDDL). None where the core has a socket, which lies in a
/// folder of the user's own.
#[cfg(not(windows))]
pub fn core_pipe_rights() -> Option<String> {
    None
}

/// Who may open the core's pipe, in Windows' notation (SDDL): the system and administrators while Noctur is
/// one, and no program that runs with fewer rights, the user's own included; else the system and the user.
#[cfg(windows)]
pub fn core_pipe_rights() -> Option<String> {
    if super::elevate::is_administrator() {
        return Some("D:P(A;;GA;;;SY)(A;;GA;;;BA)S:(ML;;NWNRNX;;;HI)".into());
    }
    // Without the user's id only the system is left, and Noctur says that the core does not answer.
    Some(format!("D:P(A;;GA;;;SY){}", user_id().map(|id| format!("(A;;GA;;;{id})")).unwrap_or_default()))
}

/// Whose an id is.
#[cfg(windows)]
pub(crate) fn account(id: &str) -> Account {
    if user_id().as_deref() == Some(id) {
        Account::Own
    } else if ADMINISTRATORS.contains(&id) {
        Account::System
    } else {
        Account::Other
    }
}

/// The id of the account this program runs as, such as "S-1-5-21-...-1001".
#[cfg(windows)]
pub(crate) fn user_id() -> Option<String> {
    use std::os::windows::io::BorrowedHandle;
    // SAFETY: the number Windows gives for "this process" is good for as long as the process runs.
    user_of(unsafe { BorrowedHandle::borrow_raw(windows_sys::Win32::System::Threading::GetCurrentProcess()) })
}

/// The id of the account a process runs as. None when Windows does not tell this program.
#[cfg(windows)]
pub(crate) fn user_of(process: std::os::windows::io::BorrowedHandle) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Threading::OpenProcessToken;

    // A TOKEN_USER with its id behind it, which has 68 bytes at most; u64 for the alignment.
    let mut buffer = [0_u64; 16];
    let mut token = std::ptr::null_mut();
    let mut written = 0;
    // SAFETY: the buffer is given with its size, Windows fills it before it is read, and the token is closed.
    unsafe {
        if OpenProcessToken(process.as_raw_handle(), TOKEN_QUERY, &raw mut token) == 0 {
            return None;
        }
        let size = size_of_val(&buffer) as u32;
        let read = GetTokenInformation(token, TokenUser, buffer.as_mut_ptr().cast(), size, &raw mut written);
        CloseHandle(token);
        if read == 0 {
            return None;
        }
        id_text((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

/// Whether a process runs as the same account as this program. False when Windows does not tell.
#[cfg(windows)]
pub fn is_of_this_account(process: u32) -> bool {
    use std::os::windows::io::{AsHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: a handle that is not null is this program's own and is closed once.
    let open = unsafe {
        let open = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        (!open.is_null()).then(|| OwnedHandle::from_raw_handle(open))
    };
    open.and_then(|open| user_of(open.as_handle())).is_some_and(|id| account(&id) == Account::Own)
}

/// The id of the account that owns a pipe. Only an administrator can have it name somebody else.
#[cfg(windows)]
pub(crate) fn owner_of(pipe: std::os::windows::io::BorrowedHandle) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
    use windows_sys::Win32::Security::OWNER_SECURITY_INFORMATION;

    let none = std::ptr::null_mut;
    let mut owner = std::ptr::null_mut();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: the handle is open for the whole call, and the descriptor, in which the owner's id lies, is freed
    // after its only use.
    unsafe {
        let read = GetSecurityInfo(
            pipe.as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &raw mut owner,
            none(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut descriptor,
        );
        if read != 0 {
            return None;
        }
        let id = id_text(owner);
        LocalFree(descriptor);
        id
    }
}

/// Linux: the core writes as the user. macOS: it runs as root with whatever settings it gets
/// (`tun_rights.rs`), so leaving out a folder would change nothing.
#[cfg(not(windows))]
pub fn ordinary_programs_write(_folder: &Path) -> bool {
    true
}

/// Whether the user's programs without administrator rights may write in a folder themselves. One that is not
/// there yet is judged by the folder it would be made in, and a link by where it leads.
#[cfg(windows)]
pub fn ordinary_programs_write(folder: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{FILE_APPEND_DATA, FILE_WRITE_DATA};
    const ADD: u32 = FILE_WRITE_DATA | FILE_APPEND_DATA;

    let user = match OrdinaryUser::of_this_program() {
        Ok(user) => user,
        Err(all_the_same) => return all_the_same,
    };
    if !folder.is_absolute() {
        return false;
    }
    let there = folder.ancestors().find_map(|at| at.canonicalize().ok());
    there.and_then(|at| user.access(&at)).is_some_and(|access| access.granted & ADD == ADD)
}

#[cfg(windows)]
struct Access {
    granted: u32,
    /// Owned by the administrators, the system, or the installer of Windows itself.
    administrators_own: bool,
}

/// The ids of the administrators, the system and Windows' own installer (TrustedInstaller).
#[cfg(windows)]
const ADMINISTRATORS: [&str; 3] =
    ["S-1-5-32-544", "S-1-5-18", "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"];

/// An id as text, such as "S-1-5-18".
///
/// # Safety
/// `id` is null or a valid id.
#[cfg(windows)]
unsafe fn id_text(id: windows_sys::Win32::Security::PSID) -> Option<String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    let mut text = std::ptr::null_mut();
    // SAFETY: the id is valid, as the caller says, and the text ends with a zero and is freed after its use.
    unsafe {
        if id.is_null() || ConvertSidToStringSidW(id, &raw mut text) == 0 {
            return None;
        }
        let length = (0..).take_while(|at| *text.add(*at) != 0).count();
        let copy = String::from_utf16(std::slice::from_raw_parts(text, length)).ok();
        LocalFree(text.cast());
        copy
    }
}

/// The user as their programs run that were not opened as administrator.
#[cfg(windows)]
struct OrdinaryUser(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for OrdinaryUser {
    fn drop(&mut self) {
        // SAFETY: the handle came from Windows and is closed once.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

#[cfg(windows)]
impl OrdinaryUser {
    /// Err(true) when there is nothing to protect: this program has no administrator rights to give away, or
    /// every program of the user has them (User Account Control is off). Err(false) when Windows does not say.
    fn of_this_program() -> Result<Self, bool> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::Security::{
            GetTokenInformation, TOKEN_LINKED_TOKEN, TOKEN_QUERY, TokenElevationType, TokenElevationTypeFull,
            TokenLinkedToken,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        if !super::elevate::is_administrator() {
            return Err(true);
        }
        let mut token = std::ptr::null_mut();
        let mut kind = 0;
        let mut linked = TOKEN_LINKED_TOKEN { LinkedToken: std::ptr::null_mut() };
        let mut written = 0;
        // SAFETY: each buffer is of the size given with it, and the token opened here is closed here.
        unsafe {
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) == 0 {
                return Err(false);
            }
            let size = size_of_val(&kind) as u32;
            let known = GetTokenInformation(
                token,
                TokenElevationType,
                (&raw mut kind).cast(),
                size,
                &raw mut written,
            );
            let size = size_of::<TOKEN_LINKED_TOKEN>() as u32;
            let found = GetTokenInformation(
                token,
                TokenLinkedToken,
                (&raw mut linked).cast(),
                size,
                &raw mut written,
            );
            CloseHandle(token);
            if known != 0 && kind != TokenElevationTypeFull {
                return Err(true);
            }
            if found == 0 || linked.LinkedToken.is_null() { Err(false) } else { Ok(Self(linked.LinkedToken)) }
        }
    }

    /// Asks Windows what the user's ordinary programs may do to the program, to its folder and to the folders
    /// above. What cannot be read counts as open to them, and so does what an ordinary user owns: an owner can
    /// give themselves every right.
    fn cannot_change(&self, program: &Path) -> bool {
        use windows_sys::Win32::Storage::FileSystem::{
            DELETE, FILE_APPEND_DATA, FILE_DELETE_CHILD, FILE_WRITE_DATA, WRITE_DAC, WRITE_OWNER,
        };
        const REPLACE: u32 = DELETE | WRITE_DAC | WRITE_OWNER;

        let may = |path: &Path, rights: u32| {
            self.access(path).is_none_or(|access| !access.administrators_own || access.granted & rights != 0)
        };
        let mut folders = program.ancestors().skip(1);
        // A file put beside a program can be a library it loads.
        let beside =
            folders.next().is_none_or(|folder| may(folder, REPLACE | FILE_DELETE_CHILD | FILE_WRITE_DATA));
        !beside
            && !may(program, REPLACE | FILE_WRITE_DATA | FILE_APPEND_DATA)
            && !folders.any(|folder| may(folder, REPLACE | FILE_DELETE_CHILD))
    }

    /// What the user may do to a file or folder, and who owns it. None when Windows does not say.
    fn access(&self, path: &Path) -> Option<Access> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
        use windows_sys::Win32::Security::{
            AccessCheck, DACL_SECURITY_INFORMATION, GENERIC_MAPPING, GROUP_SECURITY_INFORMATION,
            OWNER_SECURITY_INFORMATION, PRIVILEGE_SET,
        };
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
        };
        use windows_sys::Win32::System::SystemServices::MAXIMUM_ALLOWED;

        let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let asked = OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        let mapping = GENERIC_MAPPING {
            GenericRead: FILE_GENERIC_READ,
            GenericWrite: FILE_GENERIC_WRITE,
            GenericExecute: FILE_GENERIC_EXECUTE,
            GenericAll: FILE_ALL_ACCESS,
        };
        let none = std::ptr::null_mut;
        let mut descriptor = std::ptr::null_mut();
        let mut owner = std::ptr::null_mut();
        let (mut granted, mut allowed) = (0, 0);
        // SAFETY: the name ends with a zero, the descriptor is freed after its only use, and the privilege set
        // is given with its size.
        unsafe {
            let read = GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                asked,
                &raw mut owner,
                none(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut descriptor,
            );
            if read != 0 {
                return None;
            }
            let mut privileges: PRIVILEGE_SET = std::mem::zeroed();
            let mut size = size_of::<PRIVILEGE_SET>() as u32;
            let checked = AccessCheck(
                descriptor,
                self.0,
                MAXIMUM_ALLOWED,
                &raw const mapping,
                &raw mut privileges,
                &raw mut size,
                &raw mut granted,
                &raw mut allowed,
            );
            // The owner's id lies in the descriptor.
            let administrators_own = id_text(owner).is_some_and(|id| ADMINISTRATORS.contains(&id.as_str()));
            LocalFree(descriptor);
            (checked != 0)
                .then_some(Access { granted: if allowed == 0 { 0 } else { granted }, administrators_own })
        }
    }
}
