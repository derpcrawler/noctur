//! What the app asks Windows for: the user's language, whether to keep motion down, a file to open, the
//! size of the icon by the clock, notifications, the end of the session, and where the window is.

use std::os::windows::process::CommandExt as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use iced::window::raw_window_handle::RawWindowHandle;
use iced::{Point, Rectangle, Size, window};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};

use crate::system::{Told, tell};

/// The app's window, once it is open.
static WINDOW: AtomicIsize = AtomicIsize::new(0);

pub fn prepare_window(window: &dyn window::Window) {
    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|handle| handle.as_raw()) {
        WINDOW.store(handle.hwnd.get(), Ordering::Relaxed);
    }
}

/// The window's top left corner in points and its screen's scaling, taken together: iced's events can still
/// count in the old scaling while the window changes screens. None while it is maximized or minimized.
pub fn corner() -> Option<(Point, f32)> {
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsZoomed};
    let window = WINDOW.load(Ordering::Relaxed) as HWND;
    let mut rect = RECT::default();
    // SAFETY: plain questions about a window; for one that is gone Windows answers with 0.
    let dpi = unsafe {
        if IsIconic(window) != 0 || IsZoomed(window) != 0 || GetWindowRect(window, &mut rect) == 0 {
            return None;
        }
        GetDpiForWindow(window)
    };
    let scale = dpi as f32 / 96.0;
    (dpi > 0).then(|| (Point::new(rect.left as f32 / scale, rect.top as f32 / scale), scale))
}

/// The screens without their taskbars, in pixels, with their scaling; the main one first.
fn screens() -> Vec<(Rectangle, f32)> {
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> i32 {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut dpi, mut dpi_y) = (0, 0);
        // SAFETY: `found` is the list below, which outlives the call; the rest are out parameters.
        unsafe {
            if GetMonitorInfoW(monitor, &mut info) != 0
                && GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) == 0
            {
                let work = info.rcWork;
                let corner = Point::new(work.left as f32, work.top as f32);
                let size = Size::new((work.right - work.left) as f32, (work.bottom - work.top) as f32);
                let screen = (Rectangle::new(corner, size), dpi as f32 / 96.0);
                let found = &mut *(found as *mut Vec<(Rectangle, f32)>);
                let at = if info.dwFlags & MONITORINFOF_PRIMARY != 0 { 0 } else { found.len() };
                found.insert(at, screen);
            }
        }
        1
    }
    let mut found: Vec<(Rectangle, f32)> = Vec::new();
    // SAFETY: Windows calls `each` before this returns, with the list it is given.
    unsafe {
        EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &raw mut found as LPARAM);
    }
    found
}

/// Where to open the window: at its last place, or in the middle of the main screen when it could not be
/// reached there. iced multiplies a plain position by the main screen's scaling whatever screen it is on, so
/// the pixels are divided by it first.
pub fn position(place: crate::place::Place) -> window::Position {
    static SPOT: Mutex<Point> = Mutex::new(Point::ORIGIN);
    let screens = screens();
    let (Some(pixels), Some((_, main))) = (place.pixels(&screens), screens.first()) else {
        return window::Position::Centered;
    };
    if let Ok(mut spot) = SPOT.lock() {
        *spot = Point::new(pixels.x / main, pixels.y / main);
    }
    window::Position::SpecificWith(|_, _| SPOT.lock().map_or(Point::ORIGIN, |spot| *spot))
}

/// First thing at start: with administrator rights, takes out of the environment what could make the programs the
/// app starts load code of the user's other programs.
pub fn clean_environment() {
    if noctur_core::platform::elevate::is_administrator() {
        // SAFETY: the app has started no thread yet.
        unsafe { noctur_core::platform::environment::clean() };
    }
}

/// The packaged app runs as administrator, which the TUN needs. First thing at start: with `--renew-tasks`,
/// which the installer runs, it points the scheduled tasks at this install and ends (with
/// `--start-at-login` it makes the login task too); without administrator
/// rights it opens a copy that has them, through the task or after the system's question, and ends. True
/// when this copy ends. A development build runs as it was started.
pub fn start_as_administrator() -> bool {
    if crate::this_build::DEVELOPMENT {
        return false;
    }
    use noctur_core::platform::relaunch::AFTER_PROCESS;
    use noctur_core::platform::windows::{RENEW_WITH_LOGIN, Tasks};
    let options = crate::this_build::options();
    let tasks = Tasks { locations: &options.locations, runner: &*options.runner };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return false;
    };
    let (from_copy, args): (Vec<String>, Vec<String>) =
        std::env::args().skip(1).partition(|arg| arg.starts_with(AFTER_PROCESS));
    let has = |name: &str| args.iter().any(|arg| arg == name);
    if has(RENEW_WITH_LOGIN[0]) {
        let at_login = has(RENEW_WITH_LOGIN[1]);
        if let Err(e) = runtime.block_on(tasks.renew(at_login)) {
            // The installer shows it, and Start at Login fails with it.
            eprintln!("the scheduled tasks were not made: {e}");
            std::process::exit(1);
        }
        return true;
    }
    runtime.block_on(tasks.start_as_administrator(&args, !from_copy.is_empty()))
}

/// After the start of the packaged app: with administrator rights, the tasks run this install's launcher
/// (also those an earlier version made); and Windows knows the app's name for its notifications.
pub async fn settle(noctur: std::sync::Arc<noctur_core::Noctur>) {
    if crate::this_build::DEVELOPMENT {
        return;
    }
    if noctur_core::platform::elevate::is_administrator()
        && let Err(e) = noctur.tasks().renew(false).await
    {
        eprintln!("the scheduled tasks were not renewed: {e}");
    }
    let key = format!(r"HKCU\Software\Classes\AppUserModelId\{}", crate::this_build::APP_ID);
    let added = std::process::Command::new("reg.exe")
        .args(["add", &key, "/v", "DisplayName", "/d", "Noctur", "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    if !added.is_ok_and(|status| status.success()) {
        eprintln!("the app's name for notifications was not registered");
    }
}

/// A console program started from a windowed one opens a window of its own without this.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The user's language, such as "ru-RU".
pub fn language() -> Option<String> {
    let mut name = [0u16; 85];
    // SAFETY: the buffer holds the 85 characters the call may write.
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    (length > 1).then(|| String::from_utf16_lossy(&name[..length as usize - 1]))
}

/// Windows's "Show animations in Windows" is off.
pub fn reduces_motion() -> bool {
    let mut animates = 1i32;
    // SAFETY: the setting is a BOOL written into `animates`.
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animates).cast(), 0) };
    read != 0 && animates == 0
}

/// The size in pixels of an icon by the clock: 16 at 100%, more on a screen that is scaled.
pub fn tray_icon_size() -> u32 {
    // SAFETY: no arguments.
    let dpi = unsafe { GetDpiForSystem() };
    (16 * dpi.max(96) / 96).max(16)
}

/// Whether the desktop's Explorer runs as the same account as this app. It does not when an administrator's
/// password was given for a user without administrator rights; that user cannot read the app's own files.
pub fn explorer_is_of_this_account() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
    let mut process = 0;
    // SAFETY: a window that is gone or null gives no process, and the number is written into `process`.
    unsafe { GetWindowThreadProcessId(GetShellWindow(), &raw mut process) };
    process != 0 && noctur_core::platform::protected::is_of_this_account(process)
}

/// Has the desktop's Explorer open a link, a file or a folder: Explorer runs with the user's ordinary rights, and
/// so does what it starts. An error when there is no desktop to ask. For a thread of its own.
pub fn ask_explorer(what: &str) -> ::windows::core::Result<()> {
    use ::windows::Win32::System::Com::{
        CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IDispatch,
    };
    use ::windows::Win32::System::Variant::VARIANT;
    use ::windows::Win32::UI::Shell::{
        CSIDL_DESKTOP, IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows,
        IUnknown_QueryService, SID_STopLevelBrowser, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH,
        ShellWindows,
    };
    use ::windows::core::{BSTR, Interface};
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL};
    let none = VARIANT::default();
    // SAFETY: COM is set up for this thread, which ends with it, before the first object is asked for.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        // What opens may come to the front, as if this app had started it.
        AllowSetForegroundWindow(ASFW_ANY);
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let place = VARIANT::from(CSIDL_DESKTOP as i32);
        let desktop = windows.FindWindowSW(&place, &none, SWC_DESKTOP, &mut 0, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = IUnknown_QueryService(&desktop, &SID_STopLevelBrowser)?;
        let background: IDispatch = browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND)?;
        let explorer = background.cast::<IShellFolderViewDual>()?.Application()?;
        let show = VARIANT::from(SW_SHOWNORMAL);
        explorer.cast::<IShellDispatch2>()?.ShellExecute(&BSTR::from(what), &none, &none, &none, &show)
    }
}

/// Asks for a profile file in Windows's own panel, on a thread of its own as it waits for the answer,
/// which comes back as `Told::FileChosen`.
pub fn choose_file(title: String) {
    std::thread::spawn(move || tell(Told::FileChosen(ask_for_file(&title))));
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn ask_for_file(title: &str) -> Option<PathBuf> {
    // Pairs of a name and its patterns, each ending in a zero, and a zero after the last.
    let filter: Vec<u16> = ["YAML (*.yaml, *.yml)", "*.yaml;*.yml", "*.*", "*.*"]
        .iter()
        .flat_map(|part| wide(part))
        .chain(Some(0))
        .collect();
    let title = wide(title);
    let mut file = vec![0u16; 32_768];
    // SAFETY: every pointer stays valid for the call, the sizes are those of the buffers, and the
    // struct is zeroed before the fields the call reads are set.
    unsafe {
        let mut asked: OPENFILENAMEW = std::mem::zeroed();
        asked.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        asked.lpstrFilter = filter.as_ptr();
        asked.lpstrFile = file.as_mut_ptr();
        asked.nMaxFile = file.len() as u32;
        asked.lpstrTitle = title.as_ptr();
        asked.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&raw mut asked) == 0 {
            return None;
        }
    }
    let end = file.iter().position(|c| *c == 0).unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..end])))
}

/// Shows a notification; a click on it opens the window. Windows shows it only for an app whose name
/// (`APP_ID`) it knows: from the installer's shortcut, or for a development build from a registry key.
pub fn notify(title: &str, text: &str) {
    use tauri_winrt_notification::Toast;
    let shown = Toast::new(crate::this_build::APP_ID)
        .title(title)
        .text1(text)
        .on_activated(|_| {
            tell(Told::NoticeClicked);
            Ok(())
        })
        .show();
    if let Err(e) = shown {
        eprintln!("the notification was not shown: {e}");
    }
}

/// Names the process for the taskbar and the notifications. Before the first window.
pub fn name_the_app() {
    use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    let id = wide(crate::this_build::APP_ID);
    // SAFETY: the name ends in a zero and lives through the call.
    unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
}

/// uxtheme's unnamed functions for dark menus (ordinals 135 and 136), as Explorer and Electron call them.
/// Windows 10 1809 (build 17763) has them; before it the ordinals name other functions.
struct DarkMenus {
    /// SetPreferredAppMode; 1809 calls it AllowDarkModeForApp and takes a bool, which 1 also is.
    prefer: unsafe extern "system" fn(i32) -> i32,
    flush: unsafe extern "system" fn(),
}

fn dark_menus() -> Option<&'static DarkMenus> {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    static FOUND: std::sync::OnceLock<Option<DarkMenus>> = std::sync::OnceLock::new();
    FOUND
        .get_or_init(|| {
            if build() < 17763 {
                return None;
            }
            let name = wide("uxtheme.dll");
            // SAFETY: the library is the system's, the ordinals are looked up by number, and the functions'
            // signatures are those Windows 10 1809 and later give them.
            unsafe {
                let library =
                    LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                if library.is_null() {
                    return None;
                }
                let prefer = GetProcAddress(library, 135 as *const u8)?;
                let flush = GetProcAddress(library, 136 as *const u8)?;
                type Found = unsafe extern "system" fn() -> isize;
                Some(DarkMenus {
                    prefer: std::mem::transmute::<Found, unsafe extern "system" fn(i32) -> i32>(prefer),
                    flush: std::mem::transmute::<Found, unsafe extern "system" fn()>(flush),
                })
            }
        })
        .as_ref()
}

/// Windows's build number, from ntdll, which does not pretend an older version as GetVersionEx does.
fn build() -> u32 {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    #[repr(C)]
    struct Version {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service_pack: [u16; 128],
    }
    let name = wide("ntdll.dll");
    // SAFETY: ntdll is in every process, and RtlGetVersion fills the structure whose size it is given.
    unsafe {
        let Some(get) = GetProcAddress(GetModuleHandleW(name.as_ptr()), c"RtlGetVersion".as_ptr().cast())
        else {
            return 0;
        };
        let get = std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            unsafe extern "system" fn(*mut Version) -> i32,
        >(get);
        let mut version: Version = std::mem::zeroed();
        version.size = std::mem::size_of::<Version>() as u32;
        if get(&raw mut version) == 0 { version.build } else { 0 }
    }
}

/// Lets the tray's menu follow the system's dark mode. Windows draws a process's popup menus light unless
/// it asks for dark ones (Allow Dark: dark while the system's apps are dark). Once, at the start, before
/// the menu is first shown; a change of the system's mode flushes the menus' theme again (`procedure`).
pub fn allow_dark_menus() {
    if let Some(dark) = dark_menus() {
        // SAFETY: the functions were found for this version of Windows; 1 is Allow Dark.
        unsafe {
            (dark.prefer)(1);
            (dark.flush)();
        }
    }
}

/// Whether apps are to be dark: Windows' "apps use light theme" is 0. The registry has the new value when
/// Windows announces a change (WM_SETTINGCHANGE "ImmersiveColorSet"); uxtheme's ShouldAppsUseDarkMode, which
/// winit asks, still answers with the old one then (seen on Windows 11). Without the value, apps are light,
/// as Windows' default.
pub fn apps_dark() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("AppsUseLightTheme");
    let mut light: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the names are terminated wide strings, and the value goes into a u32 of the size given.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut light).cast(),
            &raw mut size,
        )
    };
    read == 0 && light == 0
}

/// What runs when Windows ends the session, as at a shutdown or a sign-out.
static AT_THE_END: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();

/// Runs `last` when Windows ends the session, and tells the app when the computer wakes up. Windows says
/// both only to windows, and the app's window may be closed, so a hidden one stays for the whole run, as
/// in 1.5 (`session-end.ts`). Once, at the start.
pub fn watch(last: impl Fn() + Send + Sync + 'static) {
    if AT_THE_END.set(Box::new(last)).is_err() {
        return;
    }
    std::thread::spawn(|| {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DispatchMessageW, GetMessageW, MSG, RegisterClassW, TranslateMessage, WNDCLASSW,
            WS_EX_TOOLWINDOW, WS_POPUP,
        };
        let class = wide("NocturSession");
        // SAFETY: the class and the window use names that outlive them, the procedure has the signature
        // Windows calls, and the message loop runs on the thread that made the window.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let mut kind: WNDCLASSW = std::mem::zeroed();
            kind.lpfnWndProc = Some(procedure);
            kind.hInstance = instance;
            kind.lpszClassName = class.as_ptr();
            RegisterClassW(&raw const kind);
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if window.is_null() {
                return;
            }
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&raw mut message, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&raw const message);
                DispatchMessageW(&raw const message);
            }
        }
    });
}

/// Whether the terminated wide string at `text` is `name`.
///
/// # Safety
/// `text` points at a wide string that ends with a zero.
unsafe fn named(text: *const u16, name: &str) -> bool {
    for (at, unit) in name.encode_utf16().chain([0]).enumerate() {
        // SAFETY: the string goes on until its zero, and the comparison stops at the first difference.
        if unsafe { *text.add(at) } != unit {
            return false;
        }
    }
    true
}

/// Stops the core and clears the proxy, then ends the process.
fn end_cleanly() -> ! {
    if let Some(last) = AT_THE_END.get() {
        last();
    }
    std::process::exit(0)
}

unsafe extern "system" fn procedure(
    window: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, PBT_APMRESUMEAUTOMATIC, WM_CLOSE, WM_ENDSESSION, WM_POWERBROADCAST,
        WM_QUERYENDSESSION, WM_SETTINGCHANGE,
    };
    match message {
        WM_QUERYENDSESSION => 1,
        // A shutdown or a sign-out, or the Restart Manager for an installer that needs the app's files: the
        // core stops and the proxy is cleared, and the process ends itself, since after the Restart
        // Manager's request Windows does not end it.
        WM_ENDSESSION if wparam != 0 => end_cleanly(),
        // A close request to this window, as Noctur's installer sends one: the same clean end, without the
        // question before a quit. The app may have no other window to receive it.
        WM_CLOSE => end_cleanly(),
        // The system's dark or light mode changed: the window takes the new one, read from the registry, and
        // menus shown from now on too.
        // SAFETY: Windows passes the changed setting's name, a terminated wide string, or nothing.
        WM_SETTINGCHANGE if lparam != 0 && unsafe { named(lparam as *const u16, "ImmersiveColorSet") } => {
            tell(Told::AppsDark(apps_dark()));
            if let Some(dark) = dark_menus() {
                // SAFETY: as in `allow_dark_menus`.
                unsafe { (dark.flush)() };
            }
            0
        }
        WM_POWERBROADCAST if wparam == PBT_APMRESUMEAUTOMATIC as usize => {
            tell(Told::WokeUp);
            1
        }
        // SAFETY: the arguments are the ones Windows passed.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
