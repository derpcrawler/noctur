//! Writing files that must never be half written or readable by other accounts.

use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

/// `path` with `suffix` added to its file name.
pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(suffix);
    path.with_file_name(name)
}

/// Writes `content` to a temporary file next to `path` and renames it over `path`, so a crash in the
/// middle leaves the old file whole. Only the user can read the result.
pub fn write_private(path: &Path, content: &str) -> io::Result<()> {
    let temporary = with_suffix(path, ".tmp");
    let written = (|| {
        // A leftover file would keep its own, perhaps wider, permissions.
        remove_if_present(&temporary)?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&temporary)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// Takes away other accounts' access to a file or folder that exists.
pub fn make_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            let mode = if meta.is_dir() { 0o700 } else { 0o600 };
            let _ = std::fs::set_permissions(path, PermissionsExt::from_mode(mode));
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

pub fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// `path` with "." and ".." taken out, without asking the disk.
pub fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The config file Noctur writes for the core in its work folder `work`. `path` is relative to the work
/// folder, as the core reads it. Letter case is ignored, as macOS and Windows ignore it.
pub fn is_core_config(work: &Path, path: &Path) -> bool {
    let full = lexical(&work.join(path));
    let config = lexical(&work.join(CORE_CONFIG));
    full.to_string_lossy().to_lowercase() == config.to_string_lossy().to_lowercase()
}

/// The name of that file.
pub const CORE_CONFIG: &str = "config.yaml";
