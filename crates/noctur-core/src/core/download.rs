//! Newer cores without an update of Noctur. The download is checked against the SHA-256 GitHub publishes.
//! macOS: installed by a script that runs as root and checks it again (core/install.rs), so that it may make
//! the TUN. Windows: the app runs as administrator and puts it in the install folder's `cores` itself.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};

use super::install::{CHANGED, Plan, UNSAFE_PATH, script};
use super::launch::is_core_version;
use crate::error::Error;
use crate::files::remove_if_present;
use crate::github::{Asset, hex};
use crate::noctur::Noctur;
use crate::platform::elevate::{AdminProblem, run_as_root, sh_word};
use crate::run::Command;
use crate::yaml::Map;

const REPOSITORY: &str = "MetaCubeX/mihomo";
/// An unpacked core is about 40 MB.
const LARGEST_CORE: u64 = 500 * 1024 * 1024;

/// A core on GitHub.
#[derive(Debug, Clone, PartialEq)]
pub struct CoreRelease {
    /// "v1.19.35"
    pub version: String,
    pub size: u64,
    asset: Asset,
    sha256: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CoreVersions {
    /// The downloaded core in use; None for the built-in one.
    pub active: Option<String>,
    pub downloaded: Vec<String>,
    /// None when the built-in core does not say.
    pub built_in: Option<String>,
}

impl Noctur {
    pub async fn latest_core(&self) -> Result<CoreRelease, Error> {
        let release = self.latest_release(REPOSITORY).await?;
        let version = release.tag_name;
        let wrong = |what: &str| Error::System(format!("the mihomo release {version} {what}"));
        if !is_core_version(&version) {
            return Err(wrong("has no plain version"));
        }
        let name = core_asset(&version);
        let asset = release.assets.into_iter().find(|asset| asset.name == name);
        let asset = asset.ok_or_else(|| wrong("has no file for this computer"))?;
        let sha256 = asset.sha256().ok_or_else(|| wrong("has no SHA-256"))?;
        Ok(CoreRelease { size: asset.size, version, asset, sha256 })
    }

    pub(crate) fn downloaded_versions(&self) -> Vec<String> {
        let folder = &self.paths.locations().downloaded_cores;
        let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let names = files.filter_map(|file| file.file_name().into_string().ok());
        let mut downloaded: Vec<String> = names
            .filter_map(|name| {
                let name = name.strip_suffix(std::env::consts::EXE_SUFFIX).unwrap_or(&name);
                name.strip_prefix("mihomo-").map(str::to_owned)
            })
            .filter(|version| is_core_version(version))
            .collect();
        downloaded.sort();
        downloaded
    }

    pub async fn core_versions(&self) -> CoreVersions {
        let downloaded = self.downloaded_versions();
        let active = self.app_settings().downloaded_core().filter(|version| downloaded.contains(version));
        CoreVersions {
            active,
            downloaded,
            built_in: self.ask_core_version(&self.paths.built_in_core()).await,
        }
    }

    async fn ask_core_version(&self, core: &Path) -> Option<String> {
        let command = Command::new(core, ["-v"]).limit(Some(Duration::from_secs(10)));
        let text = self.runner.read(command).await.ok()?;
        text.split_whitespace().find(|word| is_core_version(word)).map(str::to_owned)
    }

    /// Downloads a core, installs it (on macOS after a password prompt), and switches to it. One download at
    /// a time.
    pub async fn download_core(self: &Arc<Self>, release: &CoreRelease) -> Result<(), Error> {
        let _one = self.core_download.try_lock().map_err(|_| Error::Busy)?;
        // On Windows the app is an administrator and runs what it unpacks: in a folder where only
        // administrators can write, so that no program of the user can put another one there.
        let folder = if cfg!(windows) {
            self.paths.locations().downloaded_cores.clone()
        } else {
            self.paths.data().join("tmp")
        };
        let folder = PrivateFolder::new(&folder)?;
        let packed = folder.0.join("mihomo.packed");
        self.download_checked(&release.asset, &release.sha256, &packed, |_| ()).await?;
        let core = folder.0.join(format!("mihomo{}", std::env::consts::EXE_SUFFIX));
        let sha256 = unpack(packed, release.sha256.clone(), core.clone()).await?;

        // A core that does not run here, or is another version than it says, is not installed.
        let version = self.ask_core_version(&core).await;
        if version.as_ref() != Some(&release.version) {
            return Err(Error::System(format!("the downloaded core reports {version:?}")));
        }
        if cfg!(windows) {
            self.install_core_here(&core, &release.version).await?;
            drop(folder);
            return self.use_core(Some(&release.version)).await;
        }
        let shell = script(&Plan {
            source: &core.to_string_lossy(),
            sha256: &sha256,
            folder: &self.paths.locations().downloaded_cores.to_string_lossy(),
            name: &format!("mihomo-{}", release.version),
            owners: Some(("root:wheel", "root:admin")),
        });
        run_as_root(&*self.runner, &shell).await.map_err(|problem| match problem {
            AdminProblem::Failed { code: Some(CHANGED), .. } => Error::WrongChecksum,
            AdminProblem::Failed { code: Some(UNSAFE_PATH), .. } => {
                Error::System("the folder for cores is a link to another place".into())
            }
            other => other.into(),
        })?;
        drop(folder);
        self.use_core(Some(&release.version)).await
    }

    /// Switches to a downloaded core, or with None to the built-in one.
    pub async fn use_core(self: &Arc<Self>, version: Option<&str>) -> Result<(), Error> {
        if version.is_some_and(|version| !self.paths.downloaded_core(version).is_file()) {
            return Err(Error::CoreMissing(self.paths.downloaded_core(version.unwrap_or_default())));
        }
        let mut patch = Map::new();
        patch.set("downloadedCore", version.unwrap_or_default());
        if version.is_some() {
            patch.set("core", "mihomo");
        }
        let before = self.app_settings();
        self.change_app_settings(&patch)?;
        let restarted = self.restart_core().await;
        // The new core refused the config, and the one before goes on: the settings say so too. After any other
        // error the new one can come up on the next try.
        let refused = matches!(restarted, Err(Error::ProfileRejected(_) | Error::CheckTimedOut));
        if refused && self.core_is_running() {
            let old = |key: &'static str| (key, before.0.str(key).unwrap_or_default().to_owned());
            self.change_app_settings(&[old("downloadedCore"), old("core")].into_iter().collect::<Map>())?;
        }
        restarted
    }

    /// Deletes a downloaded core after a password prompt.
    pub async fn remove_core(self: &Arc<Self>, version: &str) -> Result<(), Error> {
        if !is_core_version(version) {
            return Err(Error::System(format!("not a version: {version}")));
        }
        let file = self.paths.downloaded_core(version);
        let in_use = self.app_settings().downloaded_core().as_deref() == Some(version);
        if cfg!(windows) {
            // Windows cannot delete a program that runs: the built-in core takes over first.
            if in_use {
                self.use_core(None).await?;
            }
            return Ok(remove_if_present(&file)?);
        }
        run_as_root(&*self.runner, &format!("/bin/rm -f {}", sh_word(&file.to_string_lossy()))).await?;
        if in_use {
            self.use_core(None).await?;
        }
        Ok(())
    }

    /// Windows: puts a checked core into the cores folder, which only administrators can write to and the
    /// app, running as one, can. Windows cannot replace a program that runs, so a core of the same version
    /// in use is stopped first; switching to it starts it again. When the file cannot be replaced, the old one
    /// is started again.
    async fn install_core_here(self: &Arc<Self>, core: &Path, version: &str) -> Result<(), Error> {
        let target = self.paths.downloaded_core(version);
        let folder = &self.paths.locations().downloaded_cores;
        std::fs::create_dir_all(folder)?;
        let staged = folder.join(format!("mihomo-{version}.new"));
        std::fs::copy(core, &staged)?;
        let in_use = target.exists()
            && self.app_settings().downloaded_core().as_deref() == Some(version)
            && self.core_is_running();
        if in_use {
            self.stop_core().await;
        }
        let Err(e) = std::fs::rename(&staged, &target) else { return Ok(()) };
        let _ = std::fs::remove_file(&staged);
        if in_use && let Err(e) = self.restart_core().await {
            self.log.note("Manager", &format!("starting the old core again failed: {e}"));
        }
        Err(e.into())
    }
}

/// The file of a mihomo release for this computer: the one 1.5 ships on each system.
fn core_asset(version: &str) -> String {
    if cfg!(windows) {
        format!("mihomo-windows-amd64-v1-{version}.zip")
    } else {
        let processor = if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64-v1" };
        format!("mihomo-darwin-{processor}-{version}.gz")
    }
}

/// Unpacks the core, from gzip on macOS and from a zip with one program on Windows, and gives the SHA-256
/// of what was written. The download is checked again as it is read: on macOS another program of the user
/// could have put a file of its own in its place since, which would get root rights.
async fn unpack(packed: PathBuf, sha256: String, to: PathBuf) -> Result<String, Error> {
    let work = move || {
        let packed = std::fs::read(packed)?;
        if hex(&Sha256::digest(&packed)) != sha256 {
            return Err(Error::WrongChecksum);
        }
        let mut core = Vec::new();
        if cfg!(windows) {
            core = unzip_program(&packed)?;
        } else {
            GzDecoder::new(&packed[..]).take(LARGEST_CORE).read_to_end(&mut core)?;
        }
        std::fs::write(&to, &core)?;
        #[cfg(unix)]
        std::fs::set_permissions(&to, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        Ok(hex(&Sha256::digest(&core)))
    };
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| Err(Error::System(e.to_string())))
}

/// The one program (".exe") in a zip file, as mihomo's Windows releases hold it. Only what this needs of the
/// format: the central directory's entries, stored or deflated.
fn unzip_program(zip: &[u8]) -> Result<Vec<u8>, Error> {
    let bad = |what: &str| Error::System(format!("the downloaded zip file {what}"));
    let u16_at = |at: usize| zip.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |at: usize| zip.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    // The end of the central directory: its signature, searched from the end past a comment.
    let end = (0..zip.len().saturating_sub(21)).rev().find(|&at| u32_at(at) == Some(0x0605_4b50));
    let end = end.ok_or_else(|| bad("has no directory"))?;
    let count = usize::from(u16_at(end + 10).ok_or_else(|| bad("is cut short"))?);
    let mut entry = u32_at(end + 16).ok_or_else(|| bad("is cut short"))? as usize;
    let mut programs = Vec::new();
    for _ in 0..count {
        let read = || -> Option<(u16, usize, usize, usize, String, usize)> {
            if u32_at(entry)? != 0x0201_4b50 {
                return None;
            }
            let method = u16_at(entry + 10)?;
            let packed = u32_at(entry + 20)? as usize;
            let size = u32_at(entry + 24)? as usize;
            let (name, extra, comment) = (
                usize::from(u16_at(entry + 28)?),
                usize::from(u16_at(entry + 30)?),
                usize::from(u16_at(entry + 32)?),
            );
            let local = u32_at(entry + 42)? as usize;
            let name_text = String::from_utf8_lossy(zip.get(entry + 46..entry + 46 + name)?).into_owned();
            Some((method, packed, size, local, name_text, entry + 46 + name + extra + comment))
        };
        let (method, packed, size, local, name, next) = read().ok_or_else(|| bad("has a broken entry"))?;
        if name.to_ascii_lowercase().ends_with(".exe") {
            programs.push((method, packed, size, local));
        }
        entry = next;
    }
    let [(method, packed, size, local)] = programs[..] else { return Err(bad("does not hold one program")) };
    if size as u64 > LARGEST_CORE {
        return Err(bad("holds a program too large for a core"));
    }
    if u32_at(local) != Some(0x0403_4b50) {
        return Err(bad("has a broken entry"));
    }
    let skip =
        30 + usize::from(u16_at(local + 26).unwrap_or(0)) + usize::from(u16_at(local + 28).unwrap_or(0));
    let data = zip.get(local + skip..local + skip + packed).ok_or_else(|| bad("is cut short"))?;
    let program = match method {
        0 => data.to_vec(),
        8 => {
            let mut out = Vec::with_capacity(size);
            flate2::read::DeflateDecoder::new(data).take(LARGEST_CORE).read_to_end(&mut out)?;
            out
        }
        _ => return Err(bad("is packed in a way Noctur does not read")),
    };
    if program.len() != size {
        return Err(bad("unpacks to another size than it says"));
    }
    Ok(program)
}

const PREFIX: &str = "core-";

/// A folder of its own for one download, readable by the user only and removed at the end.
struct PrivateFolder(PathBuf);

impl PrivateFolder {
    fn new(parent: &Path) -> Result<Self, Error> {
        std::fs::create_dir_all(parent)?;
        // Those of downloads that were cut off. Only one download runs at a time.
        for entry in std::fs::read_dir(parent)?.flatten() {
            if entry.file_name().to_string_lossy().starts_with(PREFIX) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        let folder = parent.join(format!("{PREFIX}{:x}", crate::cache::now_ms()));
        std::fs::create_dir(&folder)?;
        crate::files::make_private(&folder);
        Ok(PrivateFolder(folder))
    }
}

impl Drop for PrivateFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    // Guards against another program's file that takes the place of the checked download before it is
    // unpacked: on macOS it would be installed as root's.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_download_changed_after_its_check_is_not_unpacked() {
        let folder = tempfile::tempdir().unwrap();
        let (packed, core) = (folder.path().join("packed"), folder.path().join("core"));
        let gzip = |text: &[u8]| {
            let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            out.write_all(text).unwrap();
            out.finish().unwrap()
        };
        let checked = hex(&Sha256::digest(gzip(b"the core")));
        std::fs::write(&packed, gzip(b"another program")).unwrap();
        let unpacked = unpack(packed.clone(), checked.clone(), core.clone()).await;
        assert_eq!((unpacked, core.exists()), (Err(Error::WrongChecksum), false));
        std::fs::write(&packed, gzip(b"the core")).unwrap();
        assert_eq!(unpack(packed, checked, core).await, Ok(hex(&Sha256::digest(b"the core"))));
    }

    /// A zip file as mihomo's Windows releases make it: entries deflated, each in the central directory.
    fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut directory) = (Vec::new(), Vec::new());
        for (name, data) in entries {
            let mut packer = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            packer.write_all(data).unwrap();
            let packed = packer.finish().unwrap();
            let local = out.len() as u32;
            let sizes = [packed.len() as u32, data.len() as u32];
            out.extend(0x0403_4b50u32.to_le_bytes());
            out.extend([20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend(sizes[0].to_le_bytes());
            out.extend(sizes[1].to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend(0u16.to_le_bytes());
            out.extend(name.as_bytes());
            out.extend(&packed);
            directory.extend(0x0201_4b50u32.to_le_bytes());
            directory.extend([20, 0, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            directory.extend(sizes[0].to_le_bytes());
            directory.extend(sizes[1].to_le_bytes());
            directory.extend((name.len() as u16).to_le_bytes());
            directory.extend([0; 12]);
            directory.extend(local.to_le_bytes());
            directory.extend(name.as_bytes());
        }
        let start = out.len() as u32;
        out.extend(&directory);
        out.extend(0x0605_4b50u32.to_le_bytes());
        out.extend([0, 0, 0, 0]);
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((directory.len() as u32).to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out
    }

    // Guards against a newer core on Windows that cannot be used: the release is a zip with the program and
    // other files, and the program is what must come out.
    #[test]
    fn the_program_comes_out_of_a_windows_release() {
        let program = b"MZ the core".repeat(1000);
        let packed = zip(&[("README.md", b"read me"), ("mihomo-windows-amd64-v1.exe", &program)]);
        assert_eq!(unzip_program(&packed).unwrap(), program);
        assert!(unzip_program(&zip(&[("README.md", b"read me")])).is_err());
        assert!(unzip_program(&packed[..packed.len() / 2]).is_err());
    }
}
