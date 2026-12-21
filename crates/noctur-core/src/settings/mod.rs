//! The settings files in the data folder. They are the ones 1.5 uses, and settings this version does
//! not know stay in them, so a user can go back to 1.5.

pub mod app;
pub mod core;
pub mod defaults;
pub mod startup;

use std::io;
use std::path::{Path, PathBuf};

use crate::files::{make_private, with_suffix, write_private};
use crate::yaml::{Map, parse_map};

/// One settings file with its backup.
pub struct SettingsFile {
    path: PathBuf,
    valid: fn(&Map) -> bool,
    map: Map,
}

impl SettingsFile {
    /// Reads the file, its backup when the file is unreadable or not valid, and the defaults when
    /// both are.
    pub fn open(path: PathBuf, valid: fn(&Map) -> bool, defaults: fn() -> Map) -> Self {
        let backup = with_suffix(&path, ".backup");
        make_private(&path);
        make_private(&backup);
        let map = read_valid(&path, valid).or_else(|| read_valid(&backup, valid)).unwrap_or_else(defaults);
        SettingsFile { path, valid, map }
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    /// Takes `map` as the settings and saves it. The file on disk becomes the backup first, when it is
    /// valid, so a broken file never replaces the last good one. The settings count as changed even
    /// when the disk refuses them; the next save tries again.
    pub fn save(&mut self, map: Map) -> io::Result<()> {
        self.map = map;
        if let Ok(text) = std::fs::read_to_string(&self.path)
            && parse_map(&text).is_ok_and(|old| (self.valid)(&old))
        {
            write_private(&with_suffix(&self.path, ".backup"), &text)?;
        }
        write_private(&self.path, &self.map.to_yaml())
    }
}

fn read_valid(path: &Path, valid: fn(&Map) -> bool) -> Option<Map> {
    let map = parse_map(&std::fs::read_to_string(path).ok()?).ok()?;
    valid(&map).then_some(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "sysProxy:\n  enable: false\npalette: carina\nproxyMode: true\n";

    fn open(path: &Path) -> SettingsFile {
        SettingsFile::open(path.into(), app::is_valid, defaults::app)
    }

    fn patched(file: &SettingsFile, key: &str, value: &str) -> Map {
        let mut map = file.map().clone();
        map.set(key, value);
        map
    }

    // Guards against losing every setting to a file cut short by a crash or edited by hand.
    #[test]
    fn a_broken_file_gives_way_to_its_backup_and_never_replaces_it() {
        for broken in ["sysProxy: [\n", "", "palette: void\n"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("config.yaml");
            std::fs::write(&path, broken).unwrap();
            std::fs::write(with_suffix(&path, ".backup"), GOOD).unwrap();

            let mut file = open(&path);
            assert_eq!(file.map().str("palette"), Some("carina"), "{broken:?}");
            file.save(patched(&file, "background", "flat")).unwrap();

            let backup = std::fs::read_to_string(with_suffix(&path, ".backup")).unwrap();
            assert_eq!(backup, GOOD);
            let saved = open(&path);
            assert_eq!(saved.map().str("palette"), Some("carina"));
            assert_eq!(saved.map().str("background"), Some("flat"));
        }
    }

    // Guards against an app that does not start when both files are broken, and against a save that
    // leaves no copy of the settings before it.
    #[test]
    fn defaults_come_last_and_a_save_keeps_the_previous_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, "sysProxy: [\n").unwrap();
        std::fs::write(with_suffix(&path, ".backup"), "::").unwrap();
        assert_eq!(*open(&path).map(), defaults::app());

        std::fs::write(&path, GOOD).unwrap();
        let mut file = open(&path);
        file.save(patched(&file, "palette", "crab")).unwrap();
        assert_eq!(std::fs::read_to_string(with_suffix(&path, ".backup")).unwrap(), GOOD);
        assert_eq!(open(&path).map().str("palette"), Some("crab"));
    }

    // Guards against other accounts reading subscription links, also from files an older version or a
    // crash left open to everyone.
    #[cfg(unix)]
    #[test]
    fn files_are_readable_by_the_user_only() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        let all = [path.clone(), with_suffix(&path, ".backup"), with_suffix(&path, ".tmp")];
        for file in &all {
            std::fs::write(file, GOOD).unwrap();
            std::fs::set_permissions(file, PermissionsExt::from_mode(0o644)).unwrap();
        }
        let modes = || all[..2].iter().map(|f| f.metadata().unwrap().mode() & 0o777).collect::<Vec<_>>();
        let mut file = open(&path);
        assert_eq!(modes(), [0o600, 0o600]);
        file.save(patched(&file, "palette", "pine")).unwrap();
        assert_eq!(modes(), [0o600, 0o600]);
        assert!(!all[2].exists());
    }
}
