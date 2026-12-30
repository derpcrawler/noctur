//! What the app asks the system for, and what the system tells the app.

use std::path::Path;
use std::sync::OnceLock;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// Something from outside the window. Quit in the Dock comes only from macOS.
#[cfg_attr(not(target_os = "macos"), expect(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// An item of a menu, by its id.
    Chosen(String),
    /// The icon in the menu bar, with the button that does not open the menu.
    IconClicked,
    /// A menu opens or closes. It is not changed while it is open.
    MenuOpen(bool),
    /// A link with one of the app's schemes was opened.
    Link(String),
    /// The app was opened again, in the Dock or the Finder.
    Reopened,
    /// macOS: a button of the About window or the one of an update.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Pressed(WindowButton),
    /// Quit in the Dock.
    QuitAsked,
    WokeUp,
    NoticeClicked,
    /// A system-wide shortcut was pressed, by its id.
    Shortcut(u32),
    /// The answer of the panel that asks for a file; none when it was cancelled.
    FileChosen(Option<std::path::PathBuf>),
    /// Why a link, a file or a folder was not opened.
    NotOpened(String),
    /// Windows: the apps' theme changed, dark or not.
    #[cfg_attr(not(windows), allow(dead_code))]
    AppsDark(bool),
}

/// The buttons of the windows macOS draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum WindowButton {
    CheckForUpdates,
    Github,
    Licences,
    Install,
    /// Ends an update that was started.
    Cancel,
    /// Closes the window of an update.
    Close,
    /// The release's page.
    Release,
}

#[cfg(target_os = "macos")]
impl WindowButton {
    pub const ALL: [Self; 7] = [
        Self::CheckForUpdates,
        Self::Github,
        Self::Licences,
        Self::Install,
        Self::Cancel,
        Self::Close,
        Self::Release,
    ];
}

static TO_APP: OnceLock<UnboundedSender<Told>> = OnceLock::new();

/// The receiving end; once, at the start.
pub fn listen() -> UnboundedReceiver<Told> {
    let (to_app, received) = unbounded_channel();
    let _ = TO_APP.set(to_app);
    received
}

/// Passes it on to the app, from any thread.
pub fn tell(what: Told) {
    if let Some(app) = TO_APP.get() {
        let _ = app.send(what);
    }
}

/// Opens a web page in the browser. Only web links: the address can come from a subscription.
pub fn open_link(link: &str) {
    if noctur_core::profile::is_web_link(link) {
        open(link);
    }
}

/// Shows a folder in the system's file manager.
pub fn open_folder(folder: &Path) {
    let _ = std::fs::create_dir_all(folder);
    open(&folder.to_string_lossy());
}

/// Opens a file in the app the system has for it.
pub fn open_file(file: &Path) {
    open(&file.to_string_lossy());
}

/// Asks for a profile file; the answer comes as `Told::FileChosen`. macOS's panel shows no
/// title.
pub fn choose_file(title: &str) {
    #[cfg(windows)]
    crate::windows::choose_file(title.to_owned());
    #[cfg(target_os = "linux")]
    crate::linux::choose_file(title.to_owned());
    #[cfg(target_os = "macos")]
    {
        let _ = title;
        crate::mac::choose_file();
    }
}

/// On a thread of its own: Explorer can take its time, and the program is waited for, so that no dead process
/// stays behind.
fn open(what: &str) {
    let what = what.to_owned();
    std::thread::spawn(move || {
        // The app runs as administrator, and what opens a link or a file is any program of the user's choice.
        #[cfg(windows)]
        if noctur_core::platform::elevate::is_administrator()
            && (what.contains("://") || crate::windows::explorer_is_of_this_account())
            && crate::windows::ask_explorer(&what).is_ok()
        {
            return;
        }
        let (program, first) = if cfg!(windows) {
            ("rundll32.exe", Some("url.dll,FileProtocolHandler"))
        } else if cfg!(target_os = "linux") {
            ("xdg-open", None)
        } else {
            ("/usr/bin/open", None)
        };
        if let Err(e) = std::process::Command::new(program).args(first).arg(what).status() {
            tell(Told::NotOpened(format!("{program} could not be started: {e}")));
        }
    });
}

/// The user's first language, such as "ru-RU".
pub fn language() -> Option<String> {
    #[cfg(target_os = "macos")]
    return crate::mac::language();
    #[cfg(windows)]
    return crate::windows::language();
    #[cfg(target_os = "linux")]
    crate::linux::language()
}

/// Whether the desktop is a Wayland one, where a program cannot have system-wide shortcuts.
pub fn under_wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
}

/// Whether the system's apps are dark, as the app starts. On Windows the registry says it: iced's report of
/// the theme comes through winit, which asks uxtheme, whose answer lags one change behind (`windows.rs`).
/// Elsewhere iced's report is used, and on macOS the app is dark until it comes.
pub fn apps_dark() -> bool {
    #[cfg(windows)]
    return crate::windows::apps_dark();
    #[cfg(target_os = "linux")]
    return crate::linux::apps_dark();
    #[cfg(target_os = "macos")]
    true
}

pub fn reduces_motion() -> bool {
    #[cfg(target_os = "macos")]
    return crate::mac::reduces_motion();
    #[cfg(windows)]
    return crate::windows::reduces_motion();
    #[cfg(target_os = "linux")]
    crate::linux::reduces_motion()
}

/// Shows a notification of the system; a click on it opens the window.
pub fn notify(title: &str, text: &str) {
    #[cfg(target_os = "macos")]
    crate::mac::notify(title, text);
    #[cfg(windows)]
    crate::windows::notify(title, text);
    #[cfg(target_os = "linux")]
    crate::linux::notify(title, text);
}
