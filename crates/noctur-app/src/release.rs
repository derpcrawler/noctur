//! The packaged app, built with the cargo feature `release`, which only the packaging scripts turn on:
//! 1.5's name, data folder and cores folder, the core and geo files inside the app, the system's own
//! commands, the profile's ports and the TUN. Never run such a build on a Mac whose installed Noctur is
//! in use: it works on that Noctur's data and network.

use std::path::{Path, PathBuf};

use noctur_core::paths::Locations;
use noctur_core::{Error, Noctur, Options};

const NAME: &str = "noctur";
/// The name Windows knows the app by, for its notifications, as 1.5's.
#[cfg_attr(not(windows), expect(dead_code))]
pub const APP_ID: &str = "app.noctur.desktop";

pub fn options() -> Options {
    let home = std::env::home_dir().unwrap_or_default();
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    let executable = std::env::current_exe().unwrap_or_default();
    let mut options = Options::new(
        locations(cfg!(windows), &home, roaming.as_deref(), &executable),
        env!("CARGO_PKG_VERSION"),
    );
    options.older_endpoints = older_endpoints(cfg!(windows));
    // A stand-in for GitHub, for tests of the self-update on Windows, as 1.5's.
    if let Some(api) = std::env::var_os("NOCTUR_UPDATE_API") {
        options.github = api.to_string_lossy().trim_end_matches('/').to_owned();
    }
    if let Some(repository) = std::env::var_os("NOCTUR_UPDATE_REPO") {
        options.update_repository = repository.to_string_lossy().into_owned();
    }
    options
}

/// Where the packaged app finds everything. macOS: the executable is `Noctur.app/Contents/MacOS/Noctur`,
/// the core and the geo files are in `Contents/Resources`. Windows: they are in `resources` beside
/// `Noctur.exe` in the install folder, and downloaded cores in `cores` there, which only administrators
/// can write to.
fn locations(windows: bool, home: &Path, roaming: Option<&Path>, executable: &Path) -> Locations {
    let folder = executable.parent().unwrap_or(Path::new(""));
    let (data, resources, downloaded_cores) = if windows {
        let roaming = roaming.map_or_else(|| home.join("AppData").join("Roaming"), Path::to_path_buf);
        (roaming.join(NAME), folder.join("resources"), folder.join("cores"))
    } else {
        let contents = folder.parent().unwrap_or(Path::new(""));
        (
            home.join("Library/Application Support").join(NAME),
            contents.join("Resources"),
            PathBuf::from("/Library/Application Support/Noctur/cores"),
        )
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
fn older_endpoints(windows: bool) -> Vec<PathBuf> {
    if windows {
        vec![PathBuf::from(r"\\.\pipe\Noctur\mihomo")]
    } else {
        ["api", "api-noperm", "external"]
            .into_iter()
            .map(|kind| PathBuf::from(format!("/tmp/noctur-mihomo-{kind}.sock")))
            .collect()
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
            false,
            Path::new("/Users/someone"),
            None,
            Path::new("/Applications/Noctur.app/Contents/MacOS/Noctur"),
        );
        assert_eq!(mac.resources, Path::new("/Applications/Noctur.app/Contents/Resources"));
        assert_eq!(mac.data, Path::new("/Users/someone/Library/Application Support/noctur"));
        let windows = locations(
            true,
            Path::new("C:/Users/someone"),
            Some(Path::new("C:/Users/someone/AppData/Roaming")),
            Path::new("C:/Program Files/Noctur/Noctur.exe"),
        );
        assert_eq!(windows.resources, Path::new("C:/Program Files/Noctur/resources"));
        assert_eq!(windows.downloaded_cores, Path::new("C:/Program Files/Noctur/cores"));
        assert_eq!(windows.data, Path::new("C:/Users/someone/AppData/Roaming/noctur"));
    }
}
