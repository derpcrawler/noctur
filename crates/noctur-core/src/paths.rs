//! Where everything is. Every path and socket name follows from `Locations`, which the app passes in at
//! start. There is no built-in default, so a test or a development build that names its own folders
//! cannot reach the data or the core of an installed Noctur.

use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Locations {
    /// "noctur", or another name for a development build. Names the core's pipe on Windows and the
    /// login items and tasks.
    pub name: String,
    /// Settings, profiles, logs and the core's work folder.
    pub data: PathBuf,
    /// The folder with `sidecar/` (the built-in core) and `files/` (geo data).
    pub resources: PathBuf,
    /// Downloaded cores. On macOS only root can write to it.
    pub downloaded_cores: PathBuf,
    /// The app's own executable.
    pub executable: PathBuf,
    /// The user's temporary folder.
    pub temporary: PathBuf,
    /// Windows: the folder of the scheduled tasks' files.
    pub tasks: PathBuf,
}

#[derive(Debug, Clone)]
pub struct Paths {
    at: Locations,
    core_endpoint: PathBuf,
}

/// Longest path of a Unix socket on macOS, without the closing zero byte.
#[cfg(unix)]
const SOCKET_PATH_MAX: usize = 103;

impl Paths {
    /// Creates the data folder and the folder of the core's socket.
    pub fn prepare(at: Locations) -> io::Result<Self> {
        std::fs::create_dir_all(&at.data)?;
        crate::files::make_private(&at.data);
        let core_endpoint = core_endpoint(&at)?;
        Ok(Paths { at, core_endpoint })
    }

    pub fn locations(&self) -> &Locations {
        &self.at
    }

    /// The core's API: a Unix socket, or a named pipe on Windows.
    pub fn core_endpoint(&self) -> &Path {
        &self.core_endpoint
    }

    /// Where a second copy of the app reaches the first one.
    pub fn app_endpoint(&self) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!(r"\\.\pipe\{}-app", self.at.name))
        } else {
            self.core_endpoint.with_file_name("app.sock")
        }
    }

    pub fn data(&self) -> &Path {
        &self.at.data
    }

    pub fn app_settings(&self) -> PathBuf {
        self.at.data.join("config.yaml")
    }

    pub fn core_settings(&self) -> PathBuf {
        self.at.data.join("mihomo.yaml")
    }

    pub fn profile_list(&self) -> PathBuf {
        self.at.data.join("profile.yaml")
    }

    pub fn profiles(&self) -> PathBuf {
        self.at.data.join("profiles")
    }

    pub fn profile(&self, id: &str) -> PathBuf {
        self.profiles().join(format!("{id}.yaml"))
    }

    pub fn rules(&self) -> PathBuf {
        self.at.data.join("rules")
    }

    pub fn rule_changes(&self, id: &str) -> PathBuf {
        self.rules().join(format!("{id}.yaml"))
    }

    pub fn delays(&self) -> PathBuf {
        self.at.data.join("delays.json")
    }

    pub fn addresses(&self) -> PathBuf {
        self.at.data.join("addresses.json")
    }

    pub fn logs(&self) -> PathBuf {
        self.at.data.join("logs")
    }

    /// The core's work folder: one for all profiles, or one per profile.
    pub fn work(&self, profile: Option<&str>) -> PathBuf {
        let work = self.at.data.join("work");
        match profile {
            Some(id) => work.join(id),
            None => work,
        }
    }

    /// The folder the core checks a config in.
    pub fn check(&self) -> PathBuf {
        self.at.data.join("test")
    }

    pub fn updates(&self) -> PathBuf {
        self.at.data.join("updates")
    }

    pub fn bundled_files(&self) -> PathBuf {
        self.at.resources.join("files")
    }

    pub fn built_in_core(&self) -> PathBuf {
        self.at.resources.join("sidecar").join(if cfg!(windows) { "mihomo.exe" } else { "mihomo" })
    }

    /// On Windows with ".exe": Windows adds it to a program's name that has no extension.
    pub fn downloaded_core(&self, version: &str) -> PathBuf {
        self.at.downloaded_cores.join(format!("mihomo-{version}{}", std::env::consts::EXE_SUFFIX))
    }
}

#[cfg(windows)]
fn core_endpoint(at: &Locations) -> io::Result<PathBuf> {
    // Another name than 1.5's, so that its core is not taken for a leftover of this version.
    Ok(PathBuf::from(format!(r"\\.\pipe\{}-core\mihomo", at.name)))
}

/// The core makes its socket usable by every account, so the folder around it is what keeps the others
/// out. It is in the data folder, or in the user's temporary folder when that path is too long.
#[cfg(unix)]
fn core_endpoint(at: &Locations) -> io::Result<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let socket = [at.data.join("run"), at.temporary.join(format!("{}-run", at.name))]
        .into_iter()
        .map(|folder| folder.join("core.sock"))
        .find(|socket| socket.as_os_str().as_bytes().len() <= SOCKET_PATH_MAX)
        .ok_or_else(|| io::Error::other("the path of the core's socket is too long"))?;
    private_folder(socket.parent().unwrap_or(&at.data))?;
    Ok(socket)
}

/// Makes sure `folder` is a real folder of this user that nobody else can open.
#[cfg(unix)]
fn private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    match std::fs::DirBuilder::new().mode(0o700).create(folder) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let meta = std::fs::symlink_metadata(folder)?;
    let refuse = |why: &str| Err(io::Error::other(format!("{}: {why}", folder.display())));
    if !meta.is_dir() {
        return refuse("not a folder");
    }
    // SAFETY: geteuid has no arguments and cannot fail.
    if meta.uid() != unsafe { libc::geteuid() } {
        return refuse("owned by another account");
    }
    if meta.mode() & 0o077 != 0 {
        std::fs::set_permissions(folder, PermissionsExt::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    fn locations(data: &Path, temporary: &Path) -> Locations {
        Locations {
            name: "noctur-test".into(),
            data: data.into(),
            resources: data.join("resources"),
            downloaded_cores: data.join("cores"),
            executable: data.join("app"),
            temporary: temporary.into(),
            tasks: data.join("tasks"),
        }
    }

    // Guards against another account on the Mac controlling the core through its socket.
    #[test]
    fn the_socket_folder_is_closed_to_others() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir_all(data.join("run")).unwrap();
        std::fs::set_permissions(data.join("run"), PermissionsExt::from_mode(0o755)).unwrap();
        let paths = Paths::prepare(locations(&data, dir.path())).unwrap();
        let folder = paths.core_endpoint().parent().unwrap();
        assert_eq!(folder, data.join("run"));
        assert_eq!(std::fs::metadata(folder).unwrap().mode() & 0o777, 0o700);
        assert_eq!(std::fs::metadata(&data).unwrap().mode() & 0o777, 0o700);

        std::fs::remove_dir(folder).unwrap();
        symlink(dir.path(), folder).unwrap();
        assert!(Paths::prepare(locations(&data, dir.path())).is_err());
    }

    // Guards against a core that cannot start because the user's home folder has a long path.
    #[test]
    fn a_long_data_path_moves_the_socket() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("x".repeat(90));
        let paths = Paths::prepare(locations(&data, dir.path())).unwrap();
        assert_eq!(paths.core_endpoint(), dir.path().join("noctur-test-run/core.sock"));
    }
}
