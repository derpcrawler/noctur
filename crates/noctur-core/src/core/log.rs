//! The log files: one per day, with everything the core prints and Noctur's own lines.

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use chrono::{Datelike, Local, NaiveDate};

pub struct Log {
    folder: PathBuf,
    open: Mutex<Option<(NaiveDate, File)>>,
}

impl Log {
    pub fn new(folder: PathBuf) -> Self {
        Log { folder, open: Mutex::new(None) }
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

    /// A log that cannot be written must not stop anything, so errors are ignored.
    pub fn write(&self, bytes: &[u8]) {
        self.write_on(Local::now().date_naive(), bytes);
    }

    fn write_on(&self, day: NaiveDate, bytes: &[u8]) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if open.as_ref().is_none_or(|(opened, _)| *opened != day) {
            let file = File::options().create(true).append(true).open(self.path_of(day));
            *open = file.ok().map(|file| (day, file));
        }
        if let Some((_, file)) = open.as_mut() {
            let _ = file.write_all(bytes);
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
}
