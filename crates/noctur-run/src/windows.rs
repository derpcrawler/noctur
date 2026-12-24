//! The Windows calls of the update helper and the launcher's message.

use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows_sys::Win32::System::Threading::{
    INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};

use crate::update::System;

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

    /// Directly, not through the shell: which program the shell starts for an installer is looked up in classes
    /// that the user's programs can write. The installer needs this process's administrator rights, and keeps
    /// the libraries it loads in the temporary folder, so that is its own, where only administrators can write.
    fn install(&self, installer: &str, args: &[&str]) -> Result<u32, String> {
        let folder = std::path::Path::new(installer).parent().ok_or("no folder of the installer")?;
        let ended = std::process::Command::new(installer)
            .args(args)
            .envs([("TEMP", folder), ("TMP", folder)])
            .status()
            .map_err(|e| e.to_string())?;
        ended.code().map(i32::cast_unsigned).ok_or_else(|| "no exit code".into())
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
