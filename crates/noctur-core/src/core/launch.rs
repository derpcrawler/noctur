//! What happens before the core starts: which core, its config, the config check.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::process::{Launch, Priority};
use crate::config::{Generated, LogLevel};
use crate::error::Error;
use crate::event::Event;
use crate::noctur::Noctur;
use crate::platform::protected::{administrators_core, core_pipe_rights, ordinary_programs_write};
use crate::settings::app::AppSettings;
use crate::yaml::Map;

/// A start whose config the core has accepted.
pub struct Prepared {
    pub launch: Launch,
    /// The core's work folder.
    pub folder: PathBuf,
    pub providers: Vec<String>,
    pub log_level: LogLevel,
}

impl Noctur {
    /// Chooses the core. A chosen core on disk that is gone gives way to Noctur's own, and on Windows one that
    /// other programs can change or that is no core, as it would run as administrator.
    pub(crate) async fn core_program(&self) -> Result<PathBuf, Error> {
        let app = self.app_settings();
        let mut program = None;
        if !app.own_core() {
            program = app.system_core().map(PathBuf::from).filter(|path| path.is_file());
            if let Some(chosen) = program.take() {
                program = administrators_core(&chosen);
                if program.is_none() {
                    self.log.note(
                        "Manager",
                        &format!("{} is not safe to run as administrator", chosen.display()),
                    );
                    self.emit(Event::SystemCoreRefused(chosen));
                }
            }
            if program.is_none() {
                // Without the old place, so that another core can be chosen.
                let own = [("core", "mihomo"), ("systemCorePath", "")];
                self.change_app_settings(&own.into_iter().collect::<Map>())?;
            }
        }
        let program = program.unwrap_or_else(|| self.own_core(&app));
        if program.is_file() { Ok(program) } else { Err(Error::CoreMissing(program)) }
    }

    /// Noctur's own core: a downloaded one when the user chose that, else the built-in one.
    pub(crate) fn own_core_now(&self) -> PathBuf {
        self.own_core(&self.app_settings())
    }

    fn own_core(&self, app: &AppSettings) -> PathBuf {
        app.downloaded_core()
            .filter(|version| is_core_version(version))
            .map(|version| self.paths.downloaded_core(&version))
            .filter(|path| path.is_file())
            .unwrap_or_else(|| self.paths.built_in_core())
    }

    /// Builds the config from the current profile and settings and has the core check it.
    pub(super) async fn prepare_start(&self) -> Result<Prepared, Error> {
        let program = self.core_program().await?;
        let generated = self.generate()?;
        self.check_config(&program).await?;
        Ok(self.launch(program, &generated))
    }

    fn launch(&self, program: PathBuf, generated: &Generated) -> Prepared {
        let app = self.app_settings();
        let folder = self.work_folder();
        let mut env: Vec<(&'static str, OsString)> = app
            .core_switches()
            .into_iter()
            .map(|(name, on)| (name, if on { "true" } else { "false" }.into()))
            .collect();
        env.push(safe_paths(&app));
        // Keeps IPv6 in the tunnel on a network without IPv6 (config/ipv6.rs).
        env.push(("SKIP_SYSTEM_IPV6_CHECK", "true".into()));
        // Who may open the core's pipe, which asks for no password. mihomo's own choice is every local account.
        env.extend(core_pipe_rights().map(|rights| ("LISTEN_NAMEDPIPE_SDDL", rights.into())));
        let control = if cfg!(windows) { "-ext-ctl-pipe" } else { "-ext-ctl-unix" };
        Prepared {
            launch: Launch {
                program,
                args: vec![
                    "-d".into(),
                    folder.clone().into(),
                    control.into(),
                    self.paths.core_endpoint().into(),
                ],
                env,
                priority: Priority::read(app.core_priority().as_deref()),
            },
            folder,
            providers: generated.providers(),
            log_level: generated.log_level,
        }
    }

    /// Runs the core's own check of the generated config, without touching the running core.
    pub(crate) async fn check_config(&self, program: &Path) -> Result<(), Error> {
        let launch = Launch {
            program: program.into(),
            args: vec![
                "-t".into(),
                "-f".into(),
                self.config_file().into(),
                "-d".into(),
                self.paths.check().into(),
            ],
            env: vec![safe_paths(&self.app_settings())],
            priority: Priority::Normal,
        };
        let output = tokio::time::timeout(self.limits.check, launch.command().output())
            .await
            .map_err(|_| Error::CheckTimedOut)?
            .map_err(|e| Error::CoreNotStarted(e.to_string()))?;
        if output.status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let reasons: Vec<&str> = text
            .lines()
            .filter_map(|line| line.split_once("level=error").map(|(_, why)| why.trim()))
            .collect();
        Err(Error::ProfileRejected(reasons.join("\n")))
    }
}

/// The folders the user trusts the core to write in. On Windows only those where the user's own programs may
/// write as well: the settings are open to them, and the core writes as administrator. The core splits the list
/// at ";" and takes quotes out, so an entry with either would name other folders than the one looked at here.
fn safe_paths(app: &AppSettings) -> (&'static str, OsString) {
    let mut folders = app.safe_paths();
    folders.retain(|folder| !(cfg!(windows) && folder.contains([';', '"'])));
    folders.retain(|folder| ordinary_programs_write(Path::new(folder)));
    ("SAFE_PATHS", folders.join(if cfg!(windows) { ";" } else { ":" }).into())
}

/// "v1.19.35". The version becomes part of a path, so nothing else is accepted.
pub(crate) fn is_core_version(version: &str) -> bool {
    let parts: Vec<&str> = version.strip_prefix('v').unwrap_or_default().split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}
