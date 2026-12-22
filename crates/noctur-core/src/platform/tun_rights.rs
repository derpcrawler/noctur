//! The right to create a TUN. On macOS the core's file belongs to root and has the setuid bit, so the core
//! runs as root whoever starts it. On Windows the whole app runs as administrator. On Linux the core's file
//! has two capabilities, for the TUN with its routes and for DNS on port 53: the core runs as the user, and
//! who starts it with a config of their own gets no root rights.
//!
//! Everything about these rights is here, so another way to get them can take its place without a change
//! elsewhere.

use std::path::Path;

use super::elevate::{run_as_root, sh_word};
use crate::error::Error;
use crate::noctur::Noctur;

#[cfg(target_os = "macos")]
fn has_rights(core: &Path) -> bool {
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

fn grant(core: &str) -> String {
    #[cfg(target_os = "linux")]
    return format!("{FIND_SETCAP} cap_net_admin,cap_net_bind_service=+ep {core}");
    #[cfg(not(target_os = "linux"))]
    format!("/usr/sbin/chown root:admin {core} && /bin/chmod +sx {core}")
}

fn revoke(core: &str) -> String {
    #[cfg(target_os = "linux")]
    return format!("{FIND_SETCAP} -r {core}");
    #[cfg(not(target_os = "linux"))]
    format!("/bin/chmod a-s {core}")
}

impl Noctur {
    /// Whether the core may create a TUN.
    pub async fn has_tun_rights(&self) -> bool {
        if cfg!(windows) { self.is_administrator().await } else { has_rights(&self.own_core_now()) }
    }

    /// macOS and Linux: gives the core its rights, after a password prompt.
    pub async fn grant_tun_rights(&self) -> Result<(), Error> {
        let core = sh_word(&self.own_core_now().to_string_lossy());
        self.change_tun_rights(&grant(&core)).await
    }

    pub async fn revoke_tun_rights(&self) -> Result<(), Error> {
        let core = sh_word(&self.own_core_now().to_string_lossy());
        self.change_tun_rights(&revoke(&core)).await
    }

    /// A core that runs keeps the rights it started with, so it starts again.
    async fn change_tun_rights(&self, command: &str) -> Result<(), Error> {
        run_as_root(&*self.runner, command).await?;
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
