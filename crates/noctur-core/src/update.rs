//! Updating Noctur itself from its releases on GitHub.
//!
//! macOS: the package is installed while the app is open, after one password prompt; then the app opens
//! itself again. Windows: a helper waits for the app to quit, runs the installer, and opens Noctur
//! again: the new version, or the old one when the installer did not go through.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::error::Error;
use crate::event::Event;
use crate::files::remove_if_present;
use crate::github::{Asset, Release};
use crate::noctur::Noctur;
use crate::platform::elevate::{AdminProblem, is_administrator, run_as_root, sh_word};
use crate::run::Command;
use crate::task::Task;

/// A newer version.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    /// "1.6.1"
    pub version: String,
    /// The release notes, without their section on installing.
    pub notes: String,
    /// The release's page, for a system without an installer.
    pub page: String,
    file: Option<(Asset, String)>,
}

impl Update {
    /// Whether Noctur can install the release itself. Otherwise its page is all there is: there is no installer
    /// for this system, or on Windows this copy does not run as administrator.
    pub fn installable(&self) -> bool {
        self.file.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStep {
    /// Percent.
    Downloading(u8),
    /// The system asks the user.
    Confirm,
    Installing,
}

/// A version as releases are tagged: "1.6.0", "v1.6.0", or a pre-release such as "1.6.0-beta.2". It sorts
/// as semantic versioning says: a pre-release before its final version, its parts one by one, a numeric
/// part by its value (beta.10 after beta.9) and before a word.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    numbers: [u64; 3],
    /// False for a pre-release, which sorts before its final version.
    final_version: bool,
    pre: Vec<Part>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Word(String),
}

impl Version {
    fn is_beta(&self) -> bool {
        !self.final_version
    }
}

/// Anything other than a version, such as "latest" or a build's own name, is never offered.
fn read_version(text: &str) -> Option<Version> {
    let text = text.trim().trim_start_matches('v');
    let (numbers, pre) = match text.split_once('-') {
        Some((numbers, pre)) => (numbers, Some(pre)),
        None => (text, None),
    };
    let mut parts = numbers.split('.');
    let mut next = || parts.next().filter(|part| part.bytes().all(|b| b.is_ascii_digit()))?.parse().ok();
    let numbers = [next()?, next()?, next()?];
    if parts.next().is_some() {
        return None;
    }
    let pre = match pre {
        None => Vec::new(),
        Some(pre) => pre
            .split('.')
            .map(|part| match part.parse() {
                Ok(number) if part.bytes().all(|b| b.is_ascii_digit()) => Some(Part::Number(number)),
                _ if !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') => {
                    Some(Part::Word(part.to_owned()))
                }
                _ => None,
            })
            .collect::<Option<_>>()?,
    };
    Some(Version { numbers, final_version: pre.is_empty(), pre })
}

/// What a release offers to this version of the app: a newer version, never a draft, and a beta only to a
/// beta. GitHub's "latest" can be older than what runs, after a release was taken back.
fn offered(release: Release, current: &str, suffix: &str) -> Option<Update> {
    let (version, running) = (read_version(&release.tag_name)?, read_version(current)?);
    let beta = release.prerelease || version.is_beta();
    if release.draft || (beta && !running.is_beta()) || version <= running {
        return None;
    }
    let version = release.tag_name.trim_start_matches('v').to_owned();
    let name = format!("Noctur_{version}_{suffix}");
    let file = release.assets.into_iter().find(|asset| asset.name == name);
    let file = file.and_then(|asset| asset.sha256().map(|sha256| (asset, sha256)));
    let notes = release.body.unwrap_or_default();
    let notes: Vec<&str> = notes.lines().take_while(|line| !is_install_heading(line)).collect();
    Some(Update { version, notes: notes.join("\n").trim().to_owned(), page: release.html_url, file })
}

/// Windows: a copy without administrator rights has no place for the installer that other programs cannot write
/// to, and Windows's question looks the same for a file they put there.
fn for_this_copy(mut update: Update) -> Update {
    if cfg!(windows) && !is_administrator() {
        update.file = None;
    }
    update
}

fn is_install_heading(line: &str) -> bool {
    let text = line.trim_start_matches('#');
    let word = text.trim_start().split(|c: char| !c.is_alphanumeric()).next();
    text.len() < line.len() && word == Some("Install")
}

/// The end of the name of this system's package. On Linux no file has it: the three kinds of packages are
/// installed by hand, from the release's page.
const PACKAGE: &str = if cfg!(windows) {
    "x64-setup.exe"
} else if cfg!(target_os = "linux") {
    "linux"
} else {
    "arm64.pkg"
};

/// How long an update waits for GitHub to name the newest version before the offered one is installed.
const NEWEST_WAIT: Duration = Duration::from_secs(10);

/// Codes the script for macOS ends with.
const WRONG_CHECKSUM: i32 = 12;
const INSTALLER_FAILED: i32 = 13;

/// While this exists, the package's own scripts leave the running app alone; after an installation by hand
/// they quit it and open it again. Only root can write there, and macOS empties it at each start.
const SELF_UPDATE_FLAG: &str = "/private/var/run/noctur-self-update";

struct MacInstall<'a> {
    package: &'a str,
    sha256: &'a str,
    /// Created once the password was accepted, for the interface.
    marker: &'a str,
    installer: &'a str,
    flag: &'a str,
}

/// The script that runs as root. It copies the package to a folder only root can write to and checks it
/// there, so a file changed after the first check is never installed.
fn mac_script(install: &MacInstall) -> String {
    let [package, sha256, marker, installer, flag] =
        [install.package, install.sha256, install.marker, install.installer, install.flag].map(sh_word);
    format!(
        r#"folder=$(/usr/bin/mktemp -d /private/tmp/noctur-update.XXXXXX) || exit 10
trap '/bin/rm -rf "$folder"; /bin/rm -f {flag_in_trap} {marker_in_trap}' EXIT
/usr/bin/touch {marker}
/bin/cp {package} "$folder/update.pkg" || exit 11
[ "$(/usr/bin/shasum -a 256 "$folder/update.pkg" | /usr/bin/cut -d' ' -f1)" = {sha256} ] || exit {WRONG_CHECKSUM}
/usr/bin/touch {flag}
{installer} -pkg "$folder/update.pkg" -target / >/dev/null || exit {INSTALLER_FAILED}"#,
        flag_in_trap = flag.replace('\'', r"'\''"),
        marker_in_trap = marker.replace('\'', r"'\''"),
    )
}

impl Noctur {
    /// The newest version, when it is newer than this one. A final version asks for GitHub's latest release,
    /// which is never a pre-release, so it is never offered a beta. A beta reads the list of releases, so
    /// it is offered the next beta or the final version, whichever is newer.
    pub async fn check_for_update(&self) -> Result<Option<Update>, Error> {
        if !read_version(&self.version).is_some_and(|version| version.is_beta()) {
            let release = self.latest_release(&self.update_repository).await?;
            return Ok(offered(release, &self.version, PACKAGE).map(for_this_copy));
        }
        let releases = self.releases(&self.update_repository).await?;
        let newest = releases
            .into_iter()
            .filter(|release| !release.draft)
            .filter_map(|release| Some((read_version(&release.tag_name)?, release)))
            .max_by(|(one, _), (other, _)| one.cmp(other));
        Ok(newest.and_then(|(_, release)| offered(release, &self.version, PACKAGE)).map(for_this_copy))
    }

    /// What an update offered earlier has become: the newest version, since the offer can be hours old. The
    /// offer stands when nobody answers in time, or when Noctur can install only that one: a release's files
    /// can come after the release itself. `cancel_update` ends the wait with `Error::Cancelled`.
    pub async fn newest_update(&self, offered: &Update) -> Result<Update, Error> {
        tokio::select! {
            found = tokio::time::timeout(NEWEST_WAIT, self.check_for_update()) => Ok(match found {
                Ok(Ok(Some(newest))) if newest.installable() || !offered.installable() => newest,
                _ => offered.clone(),
            }),
            () = self.update_cancel.notified() => Err(Error::Cancelled),
        }
    }

    /// Downloads an update and installs it. After an Ok the caller shuts down and exits; the new version
    /// opens by itself. `cancel_update` ends the download with `Error::Cancelled`.
    pub async fn install_update(self: &Arc<Self>, update: &Update) -> Result<(), Error> {
        let _one = self.update_running.try_lock().map_err(|_| Error::Busy)?;
        let (asset, sha256) = update.file.as_ref().ok_or(Error::NoInstaller)?;
        let folder = self.update_folder();
        std::fs::create_dir_all(&folder)?;
        let package = folder.join(format!("Noctur_{}_{PACKAGE}", update.version));
        let progress = |percent| self.emit(Event::Update(UpdateStep::Downloading(percent)));
        progress(0);
        tokio::select! {
            done = self.download_checked(asset, sha256, &package, progress) => done?,
            () = self.update_cancel.notified() => return Err(Error::Cancelled),
        }
        self.emit(Event::Update(UpdateStep::Confirm));
        if cfg!(windows) {
            self.start_update_helper(&folder, &package, &update.version)
        } else {
            let installed = self.install_package(&package, sha256).await;
            let _ = remove_if_present(&package);
            installed?;
            self.open_again()
        }
    }

    /// Ends the look for the newest version or the download of an update. Nothing happens once the installation has begun.
    pub fn cancel_update(&self) {
        self.update_cancel.notify_waiters();
    }

    async fn install_package(self: &Arc<Self>, package: &Path, sha256: &str) -> Result<(), Error> {
        // Made by root once the password is accepted, so it lies where only root can write: in the user's
        // folder another program could put a link there, and root would create or touch any file it
        // points to. The number of this process keeps an old one from counting.
        let marker = PathBuf::from(format!("/private/var/run/noctur-update-{}", std::process::id()));
        let _watch = self.watch_marker(marker.clone());
        let script = mac_script(&MacInstall {
            package: &package.to_string_lossy(),
            sha256,
            marker: &marker.to_string_lossy(),
            installer: "/usr/sbin/installer",
            flag: SELF_UPDATE_FLAG,
        });
        let result = run_as_root(&*self.runner, &script).await;
        result.map_err(|problem| match problem {
            AdminProblem::Failed { code: Some(WRONG_CHECKSUM), .. } => Error::WrongChecksum,
            other => other.into(),
        })
    }

    /// Tells when the password was accepted.
    fn watch_marker(self: &Arc<Self>, marker: PathBuf) -> Task {
        let noctur = self.clone();
        Task::spawn(async move {
            while !marker.exists() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            noctur.emit(Event::Update(UpdateStep::Installing));
        })
    }

    /// Where an update is kept until it is installed. On Windows the installer and the helper run as
    /// administrator without a question, so they lie beside the install folder, where only administrators can
    /// write and no program of the user can change them.
    fn update_folder(&self) -> PathBuf {
        let app = self.paths.locations().executable.parent();
        match app.and_then(|folder| Some((folder, folder.file_name()?))) {
            Some((folder, name)) if cfg!(windows) => {
                folder.with_file_name(format!("{} Update", name.to_string_lossy()))
            }
            _ => self.paths.updates(),
        }
    }

    /// Windows: the installer replaces the files in the app's folder and closes every program started from
    /// there, so the helper runs from a copy next to the installer.
    fn start_update_helper(&self, folder: &Path, installer: &Path, version: &str) -> Result<(), Error> {
        let helper = folder.join("noctur-update.exe");
        // The launcher beside the app is the helper too (`crates/noctur-run`).
        std::fs::copy(self.tasks().launcher(), &helper)?;
        let process = std::process::id().to_string();
        let log = folder.join("update.log");
        let executable = &self.paths.locations().executable;
        let args = [
            "update".as_ref(),
            process.as_ref(),
            installer.as_os_str(),
            executable.as_os_str(),
            version.as_ref(),
            log.as_os_str(),
        ];
        Ok(self.runner.start(Command::new(helper, args))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Release {
        let version = tag.trim_start_matches('v');
        let asset = |name: String| Asset {
            name,
            digest: Some(format!("sha256:{}", "a".repeat(64))),
            ..Default::default()
        };
        Release {
            tag_name: tag.into(),
            body: Some("New look\n\n- Installs faster\n\n## Install\nOpen the file".into()),
            assets: vec![
                asset("Noctur_0.0.1_arm64.pkg".into()),
                asset(format!("Noctur_{version}_arm64.pkg")),
            ],
            ..Default::default()
        }
    }

    // Guards against an older or unfinished version installed over a newer one, and against a wrong file.
    #[test]
    fn only_newer_versions_are_offered() {
        let offer = |tag: &str, current: &str| offered(release(tag), current, "arm64.pkg");
        let update = offer("v1.10.0", "1.9.3").unwrap();
        assert_eq!(update.notes, "New look\n\n- Installs faster");
        assert_eq!(update.file.as_ref().unwrap().0.name, "Noctur_1.10.0_arm64.pkg");
        for (tag, current) in
            [("v1.9.3", "1.9.3"), ("v1.9.2", "1.9.3"), ("v2.0.0-beta.1", "1.9.3"), ("latest", "1.9.3")]
        {
            assert_eq!(offer(tag, current), None, "{tag}");
        }
        let draft = Release { prerelease: true, ..release("v2.0.0") };
        assert_eq!(offered(draft, "1.9.3", "arm64.pkg"), None);
        assert!(!offered(release("v2.0.0"), "1.9.3", "x64-setup.exe").unwrap().installable());
    }

    #[cfg(target_os = "macos")]
    mod mac {
        use super::super::*;
        use crate::github::hex;
        use crate::platform::elevate::apple_script;
        use sha2::{Digest, Sha256};
        use std::os::unix::fs::PermissionsExt;

        /// Runs the script the way the app does, through osascript, but without the password prompt and
        /// with a stand-in for the installer. Gives osascript's message and what was installed, if any.
        fn run(promised: &str) -> (String, Option<String>, bool) {
            let dir = tempfile::Builder::new().prefix("noctur's \"update\" ").tempdir().unwrap();
            let path = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
            std::fs::write(path("new.pkg"), "package").unwrap();
            let installer = format!(
                "#!/bin/sh\n[ -e {} ] && [ -e {} ] || exit 1\n/bin/cp \"$2\" {}\n",
                sh_word(&path("flag")),
                sh_word(&path("marker")),
                sh_word(&path("installed"))
            );
            std::fs::write(path("installer"), installer).unwrap();
            std::fs::set_permissions(path("installer"), PermissionsExt::from_mode(0o755)).unwrap();
            let script = mac_script(&MacInstall {
                package: &path("new.pkg"),
                sha256: &hex(&Sha256::digest(promised)),
                marker: &path("marker"),
                installer: &path("installer"),
                flag: &path("flag"),
            });
            let output = std::process::Command::new("/usr/bin/osascript")
                .args(["-e", &apple_script(&script, false)])
                .output()
                .unwrap();
            assert!(!Path::new(&path("marker")).exists(), "the marker outlives the script");
            let message = String::from_utf8(output.stderr).unwrap();
            let installed = std::fs::read_to_string(path("installed")).ok();
            assert_eq!(output.status.success(), installed.is_some());
            (message, installed, Path::new(&path("flag")).exists())
        }

        // Guards against an update that does not install from a path with quotes, whose package quits the
        // running app in the middle (the flag), or that installs a file changed after the download.
        #[test]
        fn the_script_installs_only_the_checked_package() {
            let (_, installed, flag) = run("package");
            assert_eq!((installed.as_deref(), flag), (Some("package"), false));
            let (message, installed, flag) = run("another package");
            assert!(message.trim_end().ends_with("(12)"), "{message}");
            assert_eq!((installed, flag), (None, false));
        }
    }
}
