//! The Windows calls of the update helper and the launcher's message.

use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW, SW_SHOWNORMAL};

use crate::update::{RunError, System};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct WindowsSystem;

impl System for WindowsSystem {
    fn wait_exit(&self, pid: u32, timeout: Duration) -> bool {
        // SAFETY: plain calls with a handle this function opens and closes.
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if process.is_null() {
                return true;
            }
            let waited =
                WaitForSingleObject(process, u32::try_from(timeout.as_millis()).unwrap_or(INFINITE - 1));
            CloseHandle(process);
            waited == WAIT_OBJECT_0
        }
    }

    /// With the "runas" verb: no prompt when this process runs as administrator already (the app normally
    /// does), the system's question otherwise. The installer needs administrator rights.
    fn run_as_admin(&self, file: &str, args: &[&str]) -> Result<u32, RunError> {
        let (verb, file, params) = (wide("runas"), wide(file), wide(&args.join(" ")));
        // SAFETY: the structure is zeroed, then filled with pointers to buffers that outlive the call.
        unsafe {
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = u32::try_from(size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0);
            info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
            info.lpVerb = verb.as_ptr();
            info.lpFile = file.as_ptr();
            info.lpParameters = params.as_ptr();
            info.nShow = SW_SHOWNORMAL;
            if ShellExecuteExW(&raw mut info) == 0 {
                let error = GetLastError();
                return Err(if error == ERROR_CANCELLED {
                    RunError::Cancelled
                } else {
                    RunError::Other(std::io::Error::from_raw_os_error(error as i32).to_string())
                });
            }
            if info.hProcess.is_null() {
                return Err(RunError::Other("no handle of the installer's process".into()));
            }
            // Waits for the installer only, not for the new version it opens.
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 0;
            let read = GetExitCodeProcess(info.hProcess, &raw mut code);
            CloseHandle(info.hProcess);
            if read == 0 {
                return Err(RunError::Other(std::io::Error::last_os_error().to_string()));
            }
            Ok(code)
        }
    }

    fn file_version(&self, file: &str) -> Result<String, String> {
        let file = wide(file);
        // SAFETY: the buffer has the size the system asked for, and the value found lies inside it.
        unsafe {
            let size = GetFileVersionInfoSizeW(file.as_ptr(), std::ptr::null_mut());
            if size == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let mut buffer = vec![0u8; size as usize];
            if GetFileVersionInfoW(file.as_ptr(), 0, size, buffer.as_mut_ptr().cast()) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let root = wide("\\");
            let mut value: *mut core::ffi::c_void = std::ptr::null_mut();
            let mut length = 0u32;
            let found =
                VerQueryValueW(buffer.as_ptr().cast(), root.as_ptr(), &raw mut value, &raw mut length);
            if found == 0 || value.is_null() || (length as usize) < size_of::<VS_FIXEDFILEINFO>() {
                return Err("no version information".into());
            }
            let info = value.cast::<VS_FIXEDFILEINFO>().read_unaligned();
            let (high, low) = (info.dwFileVersionMS, info.dwFileVersionLS);
            Ok(format!("{}.{}.{}.{}", high >> 16, high & 0xffff, low >> 16, low & 0xffff))
        }
    }

    fn start(&self, file: &str) -> Result<(), String> {
        std::process::Command::new(file).spawn().map(drop).map_err(|e| e.to_string())
    }
}

/// The launcher's only way to say what went wrong: it has no window or console.
pub fn message_box(text: &str) {
    let (text, title) = (wide(text), wide("Noctur"));
    // SAFETY: two strings that end with a zero and outlive the call.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR);
    }
}
