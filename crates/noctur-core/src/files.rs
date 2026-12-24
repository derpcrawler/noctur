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

/// Where the core finds `path`, which a profile names, from its work folder `work`. On Windows a path is whole
/// only with its drive: the core puts "/ui/x" and "C:x" behind its work folder, where `join` leaves it.
pub fn core_path(work: &Path, path: &Path) -> PathBuf {
    if cfg!(windows) && !path.is_absolute() {
        let text = path.to_string_lossy();
        return lexical(Path::new(&format!(r"{}\{}", work.display(), text.trim_start_matches(['/', '\\']))));
    }
    lexical(&work.join(path))
}

/// Windows: "C:x", a place on a drive that depends on the program's own folder there. No file is named so on purpose.
fn names_drive_only(path: &Path) -> bool {
    cfg!(windows) && !path.is_absolute() && path.to_string_lossy().contains(':')
}

/// The config file Noctur writes for the core in its work folder `work`. `path` is relative to the work
/// folder, as the core reads it. Letter case is ignored, as macOS and Windows ignore it. Windows has more names
/// for a file ("config.yaml.", "config.yaml::$DATA", "CONFIG~1.YAM"), so there any such name counts.
pub fn is_core_config(work: &Path, path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if cfg!(windows) && (name.contains([':', '~']) || name.ends_with(['.', ' ']) || names_drive_only(path)) {
        return true;
    }
    let full = core_path(work, path);
    let config = lexical(&work.join(CORE_CONFIG));
    full.to_string_lossy().to_lowercase() == config.to_string_lossy().to_lowercase()
}

/// Whether a file the core downloads may be saved at `path`, which is relative to the core's work folder `work`
/// as the core reads it: in a folder of its own there, so that it cannot replace what the core and Noctur keep
/// in the work folder itself (the config, the geo databases, the cache) or in the web panel's folder. The core
/// decides about places outside the work folder.
pub fn is_download_place(work: &Path, path: &Path) -> bool {
    let folded = |path: &Path| -> Vec<String> {
        lexical(path).components().map(|part| part.as_os_str().to_string_lossy().to_lowercase()).collect()
    };
    let (work, full) = (folded(work), folded(&core_path(work, path)));
    let Some(inside) = full.strip_prefix(work.as_slice()) else { return !names_drive_only(path) };
    // Windows has more names for a file, as in `is_core_config`.
    let other_name =
        |part: &String| cfg!(windows) && (part.contains([':', '~']) || part.ends_with(['.', ' ']));
    inside.len() > 1 && !inside.iter().any(|part| part == WEB_PANEL || other_name(part))
}

/// The web panel's folder in the core's work folder.
const WEB_PANEL: &str = "ui";

/// The name of the core's config in its work folder.
pub const CORE_CONFIG: &str = "config.yaml";
