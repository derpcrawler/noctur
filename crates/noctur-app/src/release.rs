//! The packaged app, built with the cargo feature `release`, which only the packaging scripts turn on:
//! 1.5's name, data folder and cores folder, the core and geo files inside the app, the system's own
//! commands, the profile's ports and the TUN. Never run such a build on a Mac whose installed Noctur is
//! in use: it works on that Noctur's data and network.

use std::path::{Path, PathBuf};

use noctur_core::paths::Locations;
use noctur_core::{Error, Noctur, Options};

const NAME: &str = "noctur";

#[derive(Debug, Clone, Copy)]
enum System {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    MacOs,
    #[cfg_attr(not(windows), allow(dead_code))]
    Windows,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Linux,
}

const SYSTEM: System = if cfg!(windows) {
    System::Windows
} else if cfg!(target_os = "linux") {
    System::Linux
} else {
    System::MacOs
};
/// The name Windows knows the app by, for its notifications, as 1.5's.
#[cfg_attr(not(windows), expect(dead_code))]
pub const APP_ID: &str = "app.noctur.desktop";

pub fn options() -> Options {
    let home = std::env::home_dir().unwrap_or_default();
    // Where the system keeps the settings of apps, when it says so.
    let settings = std::env::var_os(if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" });
    let settings = settings.map(PathBuf::from).filter(|folder| folder.is_absolute());
    let executable = std::env::current_exe().unwrap_or_default();
    let mut options =
        Options::new(locations(SYSTEM, &home, settings.as_deref(), &executable), env!("CARGO_PKG_VERSION"));
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    options.older_endpoints = older_endpoints(SYSTEM, runtime.as_deref(), &options.locations.data);
    // A stand-in for GitHub. Any program of the user could name one for good, and the app then takes the
    // updates it installs as administrator from there, so a published package has no such setting.
    #[cfg(feature = "test-update-server")]
    if let Some(api) = std::env::var_os("NOCTUR_UPDATE_API") {
        options.github = api.to_string_lossy().trim_end_matches('/').to_owned();
    }
    options
}

/// Where the packaged app finds everything. macOS: the executable is `Noctur.app/Contents/MacOS/Noctur`,
/// the core and the geo files are in `Contents/Resources`. Windows: they are in `resources` beside
/// `Noctur.exe` in the install folder, and downloaded cores in `cores` there, which only administrators
/// can write to. Linux: `resources` beside `/opt/Noctur/noctur`.
fn locations(system: System, home: &Path, settings: Option<&Path>, executable: &Path) -> Locations {
    let folder = executable.parent().unwrap_or(Path::new(""));
    let settings = |usual: &str| settings.map_or_else(|| home.join(usual), Path::to_path_buf).join(NAME);
    let (data, resources, downloaded_cores) = match system {
        System::Windows => (settings("AppData/Roaming"), folder.join("resources"), folder.join("cores")),
        System::Linux => (settings(".config"), folder.join("resources"), folder.join("cores")),
        System::MacOs => (
            home.join("Library/Application Support").join(NAME),
            folder.parent().unwrap_or(Path::new("")).join("Resources"),
            PathBuf::from("/Library/Application Support/Noctur/cores"),
        ),
    };
    Locations {
        name: NAME.into(),
        tasks: data.join("tasks"),
        data,
        resources,
        downloaded_cores,
        executable: executable.to_path_buf(),
        temporary: std::env::temp_dir(),
    }
}

/// The core sockets of 1.5, whose core must not run beside 1.6's.
fn older_endpoints(system: System, runtime: Option<&Path>, data: &Path) -> Vec<PathBuf> {
    let sockets = |folder: &Path, kinds: &[&str]| -> Vec<PathBuf> {
        kinds.iter().map(|kind| folder.join(format!("noctur-mihomo-{kind}.sock"))).collect()
    };
    match system {
        System::Windows => vec![PathBuf::from(r"\\.\pipe\Noctur\mihomo")],
        System::MacOs => sockets(Path::new("/tmp"), &["api", "api-noperm", "external"]),
        System::Linux => {
            let own = data.join("run");
            runtime
                .into_iter()
                .chain([own.as_path()])
                .flat_map(|at| sockets(at, &["api", "external"]))
                .collect()
        }
    }
}

/// Links reach the library as they come.
pub fn link(link: &str) -> String {
    link.to_owned()
}

/// Nothing to change before the core starts: the profile's ports and the TUN apply.
pub async fn prepare(_noctur: &std::sync::Arc<Noctur>) -> Result<(), Error> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a packaged app that looks for its core and geo files in the wrong folder and cannot
    // start the core.
    #[test]
    fn the_core_is_found_inside_the_installed_app() {
        let mac = locations(
            System::MacOs,
            Path::new("/Users/someone"),
            None,
            Path::new("/Applications/Noctur.app/Contents/MacOS/Noctur"),
        );
        assert_eq!(mac.resources, Path::new("/Applications/Noctur.app/Contents/Resources"));
        assert_eq!(mac.data, Path::new("/Users/someone/Library/Application Support/noctur"));
        let windows = locations(
            System::Windows,
            Path::new("C:/Users/someone"),
            Some(Path::new("C:/Users/someone/AppData/Roaming")),
            Path::new("C:/Program Files/Noctur/Noctur.exe"),
        );
        assert_eq!(windows.resources, Path::new("C:/Program Files/Noctur/resources"));
        assert_eq!(windows.downloaded_cores, Path::new("C:/Program Files/Noctur/cores"));
        assert_eq!(windows.data, Path::new("C:/Users/someone/AppData/Roaming/noctur"));
        let linux =
            locations(System::Linux, Path::new("/home/someone"), None, Path::new("/opt/Noctur/noctur"));
        assert_eq!(linux.resources, Path::new("/opt/Noctur/resources"));
        assert_eq!(linux.data, Path::new("/home/someone/.config/noctur"));
    }
}
