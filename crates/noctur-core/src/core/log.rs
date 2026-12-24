//! The log files: one per day, with everything the core prints and Noctur's own lines.
//!
//! What the core prints is in the hands of the profile, so nothing here grows without end: a long line is
//! cut, a day's file past its size moves to `<day>.old.log` and starts again, and the oldest files go when
//! all of them together are too large. The newest lines are the ones that stay.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use chrono::{Datelike, Local, NaiveDate};

/// The longest line, in bytes.
pub const MOST_LINE: usize = 16 * 1024;

/// The largest sizes in bytes. The tests pass smaller ones.
#[derive(Clone, Copy)]
struct Sizes {
    file: u64,
    /// All files together.
    folder: u64,
}

const SIZES: Sizes = Sizes { file: 10 * 1024 * 1024, folder: 100 * 1024 * 1024 };

struct Open {
    day: NaiveDate,
    file: File,
    size: u64,
}

pub struct Log {
    folder: PathBuf,
    sizes: Sizes,
    open: Mutex<Option<Open>>,
}

impl Log {
    pub fn new(folder: PathBuf) -> Self {
        Log { folder, sizes: SIZES, open: Mutex::new(None) }
    }

    /// Today's file.
    pub fn path(&self) -> PathBuf {
        self.path_of(Local::now().date_naive())
    }

    fn path_of(&self, day: NaiveDate) -> PathBuf {
        self.folder.join(format!("{}-{}-{}.log", day.year(), day.month(), day.day()))
    }

    /// Adds one of Noctur's own lines.
    pub fn note(&self, part: &str, line: &str) {
        self.write(format!("[{part}]: {line}\n").as_bytes());
    }

    /// Adds a line. A log that cannot be written must not stop anything, so errors are ignored.
    pub fn write(&self, line: &[u8]) {
        self.write_on(Local::now().date_naive(), line);
    }

    fn write_on(&self, day: NaiveDate, line: &[u8]) {
        let mut cut = line.strip_suffix(b"\n").unwrap_or(line);
        if cut.len() > MOST_LINE {
            cut = &cut[..MOST_LINE];
            // Not in the middle of a character.
            if let Err(e) = std::str::from_utf8(cut)
                && e.error_len().is_none()
            {
                cut = &cut[..e.valid_up_to()];
            }
        }
        let size = cut.len() as u64 + 1;
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if open.as_ref().is_none_or(|open| open.day != day || open.size + size > self.sizes.file) {
            // Closed first, since Windows may not move an open file.
            *open = None;
            *open = self.open_for(day, size);
        }
        if let Some(open) = open.as_mut() {
            open.size += size;
            let _ = open.file.write_all(&[cut, b"\n"].concat());
        }
    }

    /// Opens the day's file with room for `size` bytes more.
    fn open_for(&self, day: NaiveDate, size: u64) -> Option<Open> {
        let path = self.path_of(day);
        let full = |path: &Path| {
            std::fs::metadata(path).is_ok_and(|meta| meta.len() > 0 && meta.len() + size > self.sizes.file)
        };
        if full(&path) && std::fs::rename(&path, path.with_extension("old.log")).is_err() {
            // Another program holds the old file. It starts empty then.
            File::create(&path).ok()?;
        }
        self.remove_oldest();
        let file = File::options().create(true).append(true).open(&path).ok()?;
        let size = file.metadata().ok()?.len();
        Some(Open { day, file, size })
    }

    /// Makes room in the folder for one more full file.
    fn remove_oldest(&self) {
        let entries = std::fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut files: Vec<_> = entries
            .filter_map(|entry| {
                let meta = entry.metadata().ok().filter(|meta| meta.is_file())?;
                Some((meta.modified().ok()?, meta.len(), entry.path()))
            })
            .filter(|(_, _, path)| path.extension().is_some_and(|end| end == "log"))
            .collect();
        files.sort();
        let mut all: u64 = files.iter().map(|(_, size, _)| size).sum();
        for (_, size, path) in files {
            if all + self.sizes.file <= self.sizes.folder {
                break;
            }
            if std::fs::remove_file(path).is_ok() {
                all -= size;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a core that runs for weeks filling the file of the day it started, which is then
    // deleted as old while still in use.
    #[test]
    fn each_day_has_its_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::new(dir.path().into());
        let day = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        log.write_on(day, b"old\n");
        log.write_on(day.succ_opt().unwrap(), b"new\n");
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(read("2026-12-31.log"), "old\n");
        assert_eq!(read("2027-1-1.log"), "new\n");
    }

    // Guards against a profile that has the core print without end and so fills the disk: within a day,
    // over many days, and with one long line. The newest lines are the ones that stay.
    #[test]
    fn the_log_does_not_grow_without_end() {
        let dir = tempfile::tempdir().unwrap();
        let sizes = Sizes { file: 100, folder: 400 };
        let log = Log { folder: dir.path().into(), sizes, open: Mutex::new(None) };
        let files = || {
            let files = std::fs::read_dir(dir.path()).unwrap().flatten();
            files.map(|file| file.metadata().unwrap().len()).collect::<Vec<_>>()
        };
        let mut day = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        for _ in 0..10 {
            for number in 0..50 {
                log.write_on(day, format!("line {number}\n").as_bytes());
                assert!(files().iter().all(|size| *size <= 100));
                assert!(files().iter().sum::<u64>() <= 400);
            }
            day = day.succ_opt().unwrap();
        }
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        let last = read("2026-12-10.old.log") + &read("2026-12-10.log");
        assert!(last.ends_with("line 47\nline 48\nline 49\n") && last.lines().count() > 11, "{last}");

        let log = Log::new(dir.path().join("long"));
        std::fs::create_dir(dir.path().join("long")).unwrap();
        log.write_on(day, "я".repeat(MOST_LINE).as_bytes());
        log.write_on(day, b"next\n");
        let text = read("long/2026-12-11.log");
        assert!(text.len() < MOST_LINE + 10 && text.ends_with("я\nnext\n"));
    }
}
