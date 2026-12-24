//! Windows: the environment of what runs as administrator. Any program of the user can set the user's variables, and
//! Windows gives them to the user's programs that run as administrator too. The launcher (`crates/noctur-run`)
//! compiles this file as well, and the installer does the same (`packaging/windows/noctur.nsi`).

/// The start of the names that make a .NET program, such as PowerShell, load a library they name.
const LOAD_CODE: [&str; 5] = ["COR_", "CORECLR_", "COMPLUS_", "DOTNET_", "APPDOMAIN_MANAGER_"];

/// Takes out of this process, and so out of every program it starts, the variables that make one load code from a
/// place the user's programs can write to. The ones that name Windows' own folders, from which Windows and
/// PowerShell load libraries and modules, are set to where these are.
///
/// # Safety
/// No other thread may run: the first thing the program does.
pub unsafe fn clean() {
    let loads_code = |name: &std::ffi::OsString| {
        let name = name.to_string_lossy().to_ascii_uppercase();
        LOAD_CODE.iter().any(|start| name.starts_with(start))
    };
    let names: Vec<_> = std::env::vars_os().map(|(name, _)| name).filter(loads_code).collect();
    let windows = windows_folder();
    // SAFETY: no other thread reads the variables, as the caller says.
    unsafe {
        for name in names {
            std::env::remove_var(name);
        }
        if let Some(windows) = windows {
            std::env::set_var("SystemRoot", &windows);
            std::env::set_var("windir", &windows);
            // PowerShell adds the user's own modules unless this names other places than the system's setting.
            std::env::set_var("PSModulePath", windows + r"\System32\WindowsPowerShell\v1.0\Modules");
        }
    }
}

/// "C:\Windows", as Windows itself says it.
fn windows_folder() -> Option<String> {
    use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    let mut folder = [0; 260];
    // SAFETY: the buffer is given with its size.
    let length = unsafe { GetSystemWindowsDirectoryW(folder.as_mut_ptr(), folder.len() as u32) } as usize;
    String::from_utf16(folder.get(..length).filter(|folder| !folder.is_empty())?).ok()
}
