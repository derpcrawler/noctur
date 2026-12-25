//! The right to create a TUN. On macOS the core's file belongs to root and has the setuid bit, so the core
//! runs as root whoever starts it. On Windows the whole app runs as administrator. On Linux the core's file
//! has two capabilities, for the TUN with its routes and for DNS on port 53: the core runs as the user, and
//! who starts it with a config of their own gets no root rights.
//!
//! Everything about these rights is here, so another way to get them can take its place without a change
//! elsewhere.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::elevate::{AdminProblem, is_administrator, run_as_root, sh_word};
use crate::error::Error;
use crate::noctur::Noctur;

/// Which of Noctur's cores may create a TUN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TunRights {
    /// The core in use.
    pub in_use: bool,
    /// Another one: the built-in core or a downloaded one.
    pub other: bool,
}

#[cfg(target_os = "macos")]
pub(crate) fn has_rights(core: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    core.metadata().is_ok_and(|meta| meta.uid() == 0 && meta.mode() & 0o4000 != 0)
}

#[cfg(windows)]
fn has_rights(_core: &Path) -> bool {
    false
}

#[cfg(target_os = "linux")]
fn has_rights(core: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(core.as_os_str().as_bytes()) else { return false };
    let mut value = [0_u8; 24];
    // SAFETY: both names end with a zero byte, and the buffer is as long as the call is told.
    let size = unsafe {
        libc::getxattr(path.as_ptr(), c"security.capability".as_ptr(), value.as_mut_ptr().cast(), value.len())
    };
    usize::try_from(size).is_ok_and(|size| names_both_capabilities(&value[..size]))
}

/// Whether a file's capabilities, as the kernel stores them (`vfs_cap_data` in linux/capability.h), hold
/// the two the core needs. They have to be in effect from the start: the core does not turn them on itself.
#[cfg(target_os = "linux")]
fn names_both_capabilities(stored: &[u8]) -> bool {
    const NET_BIND_SERVICE: u32 = 1 << 10;
    const NET_ADMIN: u32 = 1 << 12;
    const IN_EFFECT: u32 = 1;
    let number = |at: usize| Some(u32::from_le_bytes(stored.get(at..at + 4)?.try_into().ok()?));
    let (Some(header), Some(permitted)) = (number(0), number(4)) else { return false };
    let needed = NET_BIND_SERVICE | NET_ADMIN;
    header & IN_EFFECT != 0 && permitted & needed == needed
}

/// The commands that give the rights and take them away. setcap is in /usr/sbin on Debian and Fedora and in
/// /usr/bin on Arch.
#[cfg(target_os = "linux")]
const FIND_SETCAP: &str = "PATH=/usr/sbin:/usr/bin:/sbin:/bin; export PATH; setcap";

#[cfg(target_os = "linux")]
fn grant(core: &Path) -> String {
    format!("{FIND_SETCAP} cap_net_admin,cap_net_bind_service=+ep {}", sh_word(&core.to_string_lossy()))
}

#[cfg(not(target_os = "linux"))]
fn grant(core: &Path) -> String {
    grant_if_owned(core, "root")
}

/// The script ends with this when other programs can change the core.
const NOT_PROTECTED: i32 = 3;

/// macOS: sets the setuid bit on a core that only `owner` could have put there: a plain file in a folder, both
/// owned by them and writable by nobody else. The installer and `core/install.rs` leave every core like that. The
/// script enters the folder first, so what it checked is what it changes, whatever its path leads to by then.
#[cfg(not(target_os = "linux"))]
fn grant_if_owned(core: &Path, owner: &str) -> String {
    let folder = sh_word(&core.parent().unwrap_or(Path::new("/")).to_string_lossy());
    let name = sh_word(&core.file_name().unwrap_or_default().to_string_lossy());
    format!(
        r#"cd -P {folder} && [ -f {name} ] || exit {NOT_PROTECTED}
unsafe=$(/usr/bin/find . {name} -prune \( -type l -o ! -user {owner} -o -perm +022 \)) || exit {NOT_PROTECTED}
[ -z "$unsafe" ] || exit {NOT_PROTECTED}
/bin/chmod 4755 {name}"#
    )
}

fn revoke(cores: &[PathBuf]) -> String {
    let words = cores.iter().map(|core| sh_word(&core.to_string_lossy()));
    #[cfg(target_os = "linux")]
    return format!("{FIND_SETCAP} {}", words.map(|core| format!("-r {core}")).collect::<Vec<_>>().join(" "));
    #[cfg(not(target_os = "linux"))]
    format!("/bin/chmod -h a-s {}", words.collect::<Vec<_>>().join(" "))
}

impl Noctur {
    pub async fn tun_rights(&self) -> TunRights {
        if cfg!(windows) {
            return TunRights { in_use: is_administrator(), other: false };
        }
        let in_use = self.own_core_now();
        let other = self.every_own_core().iter().any(|core| *core != in_use && has_rights(core));
        TunRights { in_use: has_rights(&in_use), other }
    }

    /// The built-in core and the downloaded ones.
    fn every_own_core(&self) -> Vec<PathBuf> {
        let downloaded = self.downloaded_versions().into_iter().map(|v| self.paths.downloaded_core(&v));
        let all = std::iter::once(self.paths.built_in_core()).chain(downloaded);
        all.filter(|core| core.is_file()).collect()
    }

    /// macOS and Linux: gives the core in use its rights, after a password prompt.
    pub async fn grant_tun_rights(self: &Arc<Self>) -> Result<(), Error> {
        self.change_tun_rights(&grant(&self.own_core_now())).await
    }

    /// Takes the rights from every core of Noctur, so that no program with them is left.
    pub async fn revoke_tun_rights(self: &Arc<Self>) -> Result<(), Error> {
        let mut cores = self.every_own_core();
        // setcap fails on a file that has no capabilities.
        cores.retain(|core| !cfg!(target_os = "linux") || has_rights(core));
        if cores.is_empty() {
            return Ok(());
        }
        self.change_tun_rights(&revoke(&cores)).await
    }

    /// A core that runs keeps the rights it started with, so it starts again.
    async fn change_tun_rights(self: &Arc<Self>, command: &str) -> Result<(), Error> {
        run_as_root(&*self.runner, command).await.map_err(|problem| match problem {
            AdminProblem::Failed { code: Some(NOT_PROTECTED), .. } if cfg!(target_os = "macos") => {
                Error::CoreNotProtected
            }
            other => other.into(),
        })?;
        if self.core_is_running() { self.restart_core().await } else { Ok(()) }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    // Guards against a core that is said to have its rights and then cannot make the TUN: capabilities that
    // are not in effect, or only one of the two. The bytes are what `setcap` stores.
    #[test]
    fn both_capabilities_have_to_be_in_effect() {
        let stored = |header: u8, low: u8| {
            let mut bytes = [0_u8; 20];
            (bytes[0], bytes[3], bytes[5]) = (header, 2, low);
            bytes
        };
        assert!(names_both_capabilities(&stored(1, 0x14)));
        assert!(!names_both_capabilities(&stored(0, 0x14)));
        assert!(!names_both_capabilities(&stored(1, 0x10)));
        assert!(!names_both_capabilities(&[]));
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    struct Place {
        _dir: tempfile::TempDir,
        core: PathBuf,
    }

    impl Place {
        /// A folder with a core, as the installer leaves them, but owned by the user who runs the test.
        fn new() -> Self {
            let dir = tempfile::Builder::new().prefix("core's place ").tempdir().unwrap();
            let folder = dir.path().join("sidecar");
            std::fs::create_dir(&folder).unwrap();
            let place = Place { core: folder.join("mihomo"), _dir: dir };
            std::fs::write(&place.core, "core").unwrap();
            place.set_mode(&folder, 0o755);
            place.set_mode(&place.core, 0o755);
            place
        }

        fn set_mode(&self, path: &Path, mode: u32) {
            std::fs::set_permissions(path, PermissionsExt::from_mode(mode)).unwrap();
        }

        fn mode(&self) -> u32 {
            self.core.metadata().unwrap().mode() & 0o7777
        }

        fn grant(&self, owner: &str) -> Option<i32> {
            run(&grant_if_owned(&self.core, owner))
        }
    }

    fn run(script: &str) -> Option<i32> {
        std::process::Command::new("/bin/sh").args(["-c", script]).status().unwrap().code()
    }

    fn me() -> String {
        // SAFETY: the call only reads the process's own user id.
        unsafe { libc::getuid() }.to_string()
    }

    // Guards against a core that gets no rights although the installer put it there, or keeps them after
    // they were taken back.
    #[test]
    fn a_protected_core_gets_its_rights_and_loses_them() {
        let place = Place::new();
        assert_eq!((place.grant(&me()), place.mode()), (Some(0), 0o4755));
        assert_eq!((run(&revoke(std::slice::from_ref(&place.core))), place.mode()), (Some(0), 0o755));
    }

    // Guards against another program becoming a root program: one of the user's, put in the core's place, or a
    // file the core's place links to.
    #[test]
    fn a_core_others_can_change_gets_no_rights() {
        let place = Place::new();
        assert_eq!((place.grant("root"), place.mode()), (Some(NOT_PROTECTED), 0o755));

        place.set_mode(place.core.parent().unwrap(), 0o775);
        assert_eq!((place.grant(&me()), place.mode()), (Some(NOT_PROTECTED), 0o755));
        place.set_mode(place.core.parent().unwrap(), 0o755);
        place.set_mode(&place.core, 0o775);
        assert_eq!((place.grant(&me()), place.mode()), (Some(NOT_PROTECTED), 0o775));
        place.set_mode(&place.core, 0o755);

        let real = place.core.with_file_name("real");
        std::fs::rename(&place.core, &real).unwrap();
        symlink(&real, &place.core).unwrap();
        assert_eq!((place.grant(&me()), place.mode()), (Some(NOT_PROTECTED), 0o755));
    }
}
