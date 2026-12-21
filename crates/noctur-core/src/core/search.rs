//! Finding cores the user has installed another way, for "use another core" in Settings.

use std::path::{Path, PathBuf};

use crate::noctur::Noctur;

impl Noctur {
    /// Programs named mihomo or clash in the places programs are installed to.
    pub fn find_cores(&self) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> =
            std::env::var_os("PATH").iter().flat_map(std::env::split_paths).collect();
        if !cfg!(windows) {
            // An app opened from the Finder gets a short PATH.
            folders.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
        }
        if let Some(home) = std::env::home_dir() {
            folders.extend([".local/bin", "bin", "scoop/shims"].map(|folder| home.join(folder)));
        }
        cores_in(&folders)
    }
}

fn cores_in(folders: &[PathBuf]) -> Vec<PathBuf> {
    let files = folders.iter().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten();
    let mut found: Vec<PathBuf> = files.map(|file| file.path()).filter(|path| is_core(path)).collect();
    found.sort();
    found.dedup();
    found
}

fn is_core(path: &Path) -> bool {
    let name = path.file_name().map(|name| name.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let named = name.starts_with("mihomo") || name.starts_with("clash");
    #[cfg(unix)]
    let runs = path.metadata().is_ok_and(|meta| {
        meta.is_file() && std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o111 != 0
    });
    #[cfg(windows)]
    let runs = path.is_file() && name.ends_with(".exe");
    named && runs
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    // Guards against offering a folder or a config file as a core.
    #[test]
    fn only_programs_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        for (name, mode) in [("mihomo", 0o755), ("mihomo.yaml", 0o644), ("other", 0o755)] {
            std::fs::write(path(name), "").unwrap();
            std::fs::set_permissions(path(name), PermissionsExt::from_mode(mode)).unwrap();
        }
        std::fs::create_dir(path("clash-configs")).unwrap();
        let folders = [dir.path().to_owned(), dir.path().to_owned(), "/nonexistent".into()];
        assert_eq!(cores_in(&folders), [path("mihomo")]);
    }
}
