//! macOS: files the core left as root's. With its rights the core runs as root, and what it makes in its work
//! folder belongs to root: the file with the chosen servers, the rule sets and their folder. A core without the
//! rights runs as the user and can only read them: it forgets the chosen servers and refuses each update of a rule
//! set. The work folder is the user's, so copies of their own can take the places of these files, without a
//! password.

use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The end of the name of a folder of root's that was replaced. Only root can empty it, so it stays.
const REPLACED: &str = ".replaced";
const COPY: &str = ".copy";

/// Makes everything in this folder the user's to write. A link is left as it is.
pub(crate) fn take_over(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let (path, kind) = (entry.path(), entry.file_type()?);
        if entry.file_name().as_bytes().ends_with(REPLACED.as_bytes()) {
            continue;
        }
        if writable(&path) {
            if kind.is_dir() {
                take_over(&path)?;
            }
        } else if kind.is_dir() || kind.is_file() {
            replace(&path, kind.is_dir())?;
        }
    }
    Ok(())
}

fn writable(path: &Path) -> bool {
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: the name ends with a zero byte.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}

fn replace(path: &Path, is_folder: bool) -> io::Result<()> {
    let copy = with_end(path, COPY);
    if is_folder {
        let _ = fs::remove_dir_all(&copy);
        copy_folder(path, &copy)?;
        // A folder takes no other folder's place, so the old one goes aside first.
        let aside = (0..).map(|n| with_end(path, &format!(".{n}{REPLACED}"))).find(|aside| !aside.exists());
        let aside = aside.unwrap_or_default();
        fs::rename(path, &aside)?;
        fs::rename(&copy, path)?;
        let _ = fs::remove_dir_all(&aside);
        return Ok(());
    }
    copy_file(path, &copy)?;
    fs::rename(&copy, path)
}

fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (kind, to) = (entry.file_type()?, to.join(entry.file_name()));
        if kind.is_dir() {
            copy_folder(&entry.path(), &to)?;
        } else if kind.is_file() {
            copy_file(&entry.path(), &to)?;
        }
    }
    Ok(())
}

fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    let _ = fs::remove_file(to);
    fs::copy(from, to)?;
    fs::set_permissions(to, PermissionsExt::from_mode(from.metadata()?.permissions().mode() & 0o777 | 0o600))
}

fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    name.into()
}
