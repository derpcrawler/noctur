//! The part of installing a downloaded core that runs as root.
//!
//! The downloaded file is in a folder the user, and so any program of the user, can write to. The script
//! therefore copies it once into a folder only root can write to and checks the SHA-256 of that copy
//! against the one computed from the checked download. Only then it sets the owner and the setuid bit and
//! puts the copy in place. A file swapped after the first check is never installed.

use crate::platform::elevate::sh_word;

pub struct Plan<'a> {
    /// The unpacked core, in the user's folder.
    pub source: &'a str,
    pub sha256: &'a str,
    /// The folder for downloaded cores.
    pub folder: &'a str,
    /// The file name there.
    pub name: &'a str,
    /// Owners of the folder and the file; None leaves them, for tests, which have no root.
    pub owners: Option<(&'a str, &'a str)>,
}

/// The script ends with one of these when it refuses.
pub const UNSAFE_PATH: i32 = 3;
pub const CHANGED: i32 = 4;

pub fn script(plan: &Plan) -> String {
    let parent = plan.folder.rsplit_once('/').map_or("/", |(parent, _)| parent);
    let (folder, parent) = (sh_word(plan.folder), sh_word(parent));
    let target = sh_word(&format!("{}/{}", plan.folder, plan.name));
    let staging = sh_word(&format!("{}/.staging.XXXXXX", plan.folder));
    let (source, sha256) = (sh_word(plan.source), sh_word(plan.sha256));
    let (own_folder, own_file) = match plan.owners {
        Some((of_folder, of_file)) => (
            format!("/usr/sbin/chown {} {folder}", sh_word(of_folder)),
            format!("/usr/sbin/chown {} \"$stage/core\"", sh_word(of_file)),
        ),
        None => (":".into(), ":".into()),
    };
    format!(
        r#"set -eu
umask 022
[ ! -L {parent} ] || exit {UNSAFE_PATH}
[ ! -L {folder} ] || exit {UNSAFE_PATH}
/bin/mkdir -p {folder}
{own_folder}
/bin/chmod 755 {folder}
[ ! -L {target} ] || exit {UNSAFE_PATH}
stage=$(/usr/bin/mktemp -d {staging})
trap '/bin/rm -rf "$stage"' EXIT
/bin/chmod 700 "$stage"
/bin/cp {source} "$stage/core"
[ "$(/usr/bin/shasum -a 256 "$stage/core" | /usr/bin/cut -d' ' -f1)" = {sha256} ] || exit {CHANGED}
{own_file}
/bin/chmod 4755 "$stage/core"
/bin/mv -f "$stage/core" {target}"#
    )
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::github::hex;
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::{MetadataExt, symlink};
    use std::path::PathBuf;

    const NAME: &str = "mihomo-v1.19.99";
    const GOOD: &str = "#!/bin/sh\necho good\n";

    struct Place {
        _dir: tempfile::TempDir,
        source: PathBuf,
        folder: PathBuf,
    }

    impl Place {
        fn new() -> Self {
            let dir = tempfile::Builder::new().prefix("core's place ").tempdir().unwrap();
            let place = Place {
                source: dir.path().join("mihomo"),
                folder: dir.path().join("Noctur/cores"),
                _dir: dir,
            };
            std::fs::create_dir(place.folder.parent().unwrap()).unwrap();
            std::fs::write(&place.source, GOOD).unwrap();
            place
        }

        fn install(&self) -> Option<i32> {
            let sha256 = hex(&Sha256::digest(GOOD));
            let script = script(&Plan {
                source: self.source.to_str().unwrap(),
                sha256: &sha256,
                folder: self.folder.to_str().unwrap(),
                name: NAME,
                owners: None,
            });
            std::process::Command::new("/bin/sh").args(["-c", &script]).status().unwrap().code()
        }

        fn files(&self) -> Vec<String> {
            let entries = std::fs::read_dir(&self.folder).into_iter().flatten().flatten();
            entries.map(|e| e.file_name().into_string().unwrap()).collect()
        }
    }

    // Guards against a core without the right to create a TUN, and folders left behind.
    #[test]
    fn a_checked_core_is_installed() {
        let place = Place::new();
        assert_eq!(place.install(), Some(0));
        assert_eq!(place.files(), [NAME]);
        let file = place.folder.join(NAME);
        assert_eq!(file.metadata().unwrap().mode() & 0o7777, 0o4755);
        assert_eq!(std::fs::read_to_string(file).unwrap(), GOOD);
    }

    // Guards against a program of the user becoming a root program: swapped while the password prompt is
    // open, or put in place of the folder or the file as a link to somewhere else.
    #[test]
    fn nothing_else_gets_root_rights() {
        let place = Place::new();
        assert_eq!(place.install(), Some(0));
        std::fs::write(&place.source, "swapped").unwrap();
        assert_eq!(place.install(), Some(CHANGED));
        assert_eq!(place.files(), [NAME]);
        assert_eq!(std::fs::read_to_string(place.folder.join(NAME)).unwrap(), GOOD);

        let place = Place::new();
        std::fs::create_dir(&place.folder).unwrap();
        let elsewhere = place.source.with_file_name("elsewhere");
        std::fs::write(&elsewhere, "untouched").unwrap();
        symlink(&elsewhere, place.folder.join(NAME)).unwrap();
        assert_eq!(place.install(), Some(UNSAFE_PATH));
        assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "untouched");

        let place = Place::new();
        let real = place.source.with_file_name("real");
        std::fs::create_dir(&real).unwrap();
        symlink(&real, &place.folder).unwrap();
        assert_eq!(place.install(), Some(UNSAFE_PATH));
        assert_eq!(std::fs::read_dir(&real).unwrap().count(), 0);
    }
}
