//! The right to create a TUN. On macOS the core's file belongs to root and has the setuid bit, so the core
//! runs as root whoever starts it. On Windows the whole app runs as administrator.
//!
//! Everything about these rights is here, so another way to get them can take its place without a change
//! elsewhere.

use std::path::Path;

use super::elevate::{run_as_root, sh_word};
use crate::error::Error;
use crate::noctur::Noctur;

#[cfg(unix)]
fn runs_as_root(core: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    core.metadata().is_ok_and(|meta| meta.uid() == 0 && meta.mode() & 0o4000 != 0)
}

#[cfg(not(unix))]
fn runs_as_root(_core: &Path) -> bool {
    false
}

impl Noctur {
    /// Whether the core may create a TUN.
    pub async fn has_tun_rights(&self) -> bool {
        if cfg!(windows) { self.is_administrator().await } else { runs_as_root(&self.own_core_now()) }
    }

    /// macOS: gives the core root rights, after a password prompt. They apply from its next start on.
    pub async fn grant_tun_rights(&self) -> Result<(), Error> {
        let core = sh_word(&self.own_core_now().to_string_lossy());
        Ok(run_as_root(&*self.runner, &format!("/usr/sbin/chown root:admin {core} && /bin/chmod +sx {core}"))
            .await?)
    }

    pub async fn revoke_tun_rights(&self) -> Result<(), Error> {
        let core = sh_word(&self.own_core_now().to_string_lossy());
        Ok(run_as_root(&*self.runner, &format!("/bin/chmod a-s {core}")).await?)
    }
}
