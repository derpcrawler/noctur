//! A line for every opening and closing of the window, with the way it came, and for its focus: to find out
//! what closed it when nobody meant to. It goes to `window.log` in the data folder's logs, which the start
//! clears with the other logs after the days they are kept; past `MOST` bytes it moves to `window.old.log`
//! and starts again, so the two stay small. Nothing personal goes in: only what happened to the window.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::OnceLock;

static FILE: OnceLock<PathBuf> = OnceLock::new();
const MOST: u64 = 256 * 1024;

/// Where the lines go; once, when the data folder is known.
pub fn start(logs: PathBuf) {
    let _ = std::fs::create_dir_all(&logs);
    let _ = FILE.set(logs.join("window.log"));
}

/// Writes one line with the time. Before `start`, and when the file cannot be written, nothing happens.
pub fn note(what: &str) {
    let Some(file) = FILE.get() else { return };
    if std::fs::metadata(file).is_ok_and(|meta| meta.len() > MOST) {
        let _ = std::fs::rename(file, file.with_file_name("window.old.log"));
    }
    let line = format!("{} {what}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"));
    if let Ok(mut out) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = out.write_all(line.as_bytes());
    }
}
