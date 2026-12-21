//! The update helper on Windows (`noctur_core::update`). The app copies this program out of the install
//! folder, starts it as
//!
//!     noctur-run.exe update <app's process id> <installer> <app> <new version> <log file>
//!
//! and quits. The helper waits for the app to exit, runs the installer silently and waits for it, and opens
//! the current version again unless the new version is installed. Every step goes to the log file. It must
//! not run from the install folder: the installer closes every program started from there and replaces the
//! files.
//!
//! The steps are kept apart from the Windows calls (`windows.rs`), so that they are tested on any system.

use std::io::Write as _;
use std::time::Duration;

/// Silent, as an update (the installer closes the app if it still runs), and open the new version when done.
/// 1.5's helper passes the same, so 1.5 can update to 1.6.
pub const INSTALLER_ARGS: [&str; 3] = ["/S", "--updated", "--force-run"];

/// How long the app may take to quit before the installer runs anyway; it closes the app itself.
const APP_EXIT: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub enum RunError {
    /// The administrator prompt was declined. Only Windows's prompt gives it, and the tests.
    #[cfg_attr(not(windows), allow(dead_code))]
    Cancelled,
    Other(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::Cancelled => f.write_str("the administrator prompt was declined"),
            RunError::Other(problem) => f.write_str(problem),
        }
    }
}

pub trait System {
    /// Whether the process is gone within `timeout`.
    fn wait_exit(&self, pid: u32, timeout: Duration) -> bool;
    /// Starts the program as administrator, and gives its exit code once it has ended.
    fn run_as_admin(&self, file: &str, args: &[&str]) -> Result<u32, RunError>;
    /// A program's file version, "major.minor.patch.build".
    fn file_version(&self, file: &str) -> Result<String, String>;
    fn start(&self, file: &str) -> Result<(), String>;
}

pub struct Job<'a> {
    pub pid: u32,
    pub installer: &'a str,
    pub app: &'a str,
    pub version: &'a str,
}

/// Whether the app's file version after the installer ran is the new version's: its numbers are the new
/// version's ("1.6.0" of "1.6.0-beta.2", whose file version holds numbers only) and its build is not the
/// one that ran before, since two betas of one version share the numbers.
fn installed(after: &str, before: Option<&str>, version: &str) -> bool {
    let numbers = version.split('-').next().unwrap_or(version);
    after.strip_prefix(numbers).is_some_and(|rest| rest.starts_with('.')) && Some(after) != before
}

/// Runs the steps, and says whether it opened the current version again.
pub fn update(job: &Job, system: &impl System, log: &mut dyn FnMut(String)) -> bool {
    if system.wait_exit(job.pid, APP_EXIT) {
        log(format!("app (process {}) exited", job.pid));
    } else {
        log(format!(
            "app (process {}) still running after {APP_EXIT:?}, starting the installer anyway",
            job.pid
        ));
    }
    let before = system.file_version(job.app).ok();
    log(format!("starting {} {}", job.installer, INSTALLER_ARGS.join(" ")));
    match system.run_as_admin(job.installer, &INSTALLER_ARGS) {
        Err(problem) => log(format!("the installer did not start: {problem}")),
        Ok(code @ 1..) => log(format!("the installer exited with code {code}")),
        Ok(0) => {
            log("the installer exited with code 0".into());
            // A silent installation that gives up (the app's files in use) can exit with 0 too.
            match system.file_version(job.app) {
                Err(problem) => log(format!("could not read the installed version: {problem}")),
                Ok(version) if !installed(&version, before.as_deref(), job.version) => {
                    log(format!("the installed version is {version}, not {}", job.version));
                }
                Ok(version) => {
                    log(format!("version {version} installed"));
                    return false;
                }
            }
        }
    }
    log(format!("opening {} again", job.app));
    if let Err(problem) = system.start(job.app) {
        log(format!("could not open it: {problem}"));
    }
    true
}

/// Reads the arguments, opens the log and runs the update. 0 when the new version was installed, 1 when the
/// current one was opened again, 2 for wrong arguments.
pub fn run_update(args: &[String], system: &impl System) -> i32 {
    let [pid, installer, app, version, log_file] = args else { return 2 };
    let Ok(pid) = pid.parse() else { return 2 };
    let job = Job { pid, installer, app, version };
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(log_file).ok();
    let mut log = |line: String| {
        if let Some(file) = file.as_mut() {
            let _ = writeln!(file, "{} {line}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"));
        }
    };
    log(format!("update to {version} started"));
    let reopened = update(&job, system, &mut log);
    // The installer is not used again either way: a new attempt downloads it again.
    if let Err(e) = std::fs::remove_file(installer)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log(format!("could not remove the installer: {e}"));
    }
    i32::from(reopened)
}

/// Away from Windows: nothing to wait for or install.
#[cfg(not(windows))]
pub struct Unsupported;

#[cfg(not(windows))]
impl System for Unsupported {
    fn wait_exit(&self, _pid: u32, _timeout: Duration) -> bool {
        true
    }

    fn run_as_admin(&self, _file: &str, _args: &[&str]) -> Result<u32, RunError> {
        Err(RunError::Other("the update helper works on Windows only".into()))
    }

    fn file_version(&self, _file: &str) -> Result<String, String> {
        Err("the update helper works on Windows only".into())
    }

    fn start(&self, _file: &str) -> Result<(), String> {
        Err("the update helper works on Windows only".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        result: fn() -> Result<u32, RunError>,
        /// The app's file version before and after the installer ran.
        versions: RefCell<Vec<&'static str>>,
        ran_with: RefCell<Vec<String>>,
        started: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(result: fn() -> Result<u32, RunError>, before: &'static str, after: &'static str) -> Fake {
            let versions = RefCell::new(vec![after, before]);
            Fake { result, versions, ran_with: RefCell::default(), started: RefCell::default() }
        }
    }

    impl System for Fake {
        fn wait_exit(&self, _pid: u32, _timeout: Duration) -> bool {
            true
        }

        fn run_as_admin(&self, _file: &str, args: &[&str]) -> Result<u32, RunError> {
            *self.ran_with.borrow_mut() = args.iter().map(|arg| (*arg).to_owned()).collect();
            (self.result)()
        }

        fn file_version(&self, _file: &str) -> Result<String, String> {
            let mut versions = self.versions.borrow_mut();
            let version = if versions.len() > 1 { versions.pop() } else { versions.last().copied() };
            Ok(version.unwrap_or_default().into())
        }

        fn start(&self, file: &str) -> Result<(), String> {
            self.started.borrow_mut().push(file.into());
            Ok(())
        }
    }

    const JOB: Job =
        Job { pid: 1, installer: r"C:\updates\setup.exe", app: r"C:\Noctur\Noctur.exe", version: "1.6.1" };
    const BETA: Job = Job { version: "1.6.0-beta.2", ..JOB };

    // Guards against the update that does not install: the app has quit already, and unless the helper opens
    // it again the user is left without Noctur, and without its proxy, on the old version.
    #[test]
    fn the_current_version_opens_again_when_the_update_is_not_installed() {
        let cases: [(&str, Job, Fake); 4] = [
            ("the installer fails", JOB, Fake::new(|| Ok(2), "1.6.0.200", "1.6.0.200")),
            ("the installer gives up and exits with 0", JOB, Fake::new(|| Ok(0), "1.6.0.200", "1.6.0.200")),
            (
                "the administrator prompt is declined",
                JOB,
                Fake::new(|| Err(RunError::Cancelled), "1.6.0.200", "1.6.0.200"),
            ),
            // Two betas of 1.6.0 have the same numbers; only the build tells them apart.
            ("the installer gives up between two betas", BETA, Fake::new(|| Ok(0), "1.6.0.200", "1.6.0.200")),
        ];
        for (case, job, fake) in cases {
            assert!(update(&job, &fake, &mut |_| {}), "{case}");
            assert_eq!(*fake.started.borrow(), [job.app], "{case}");
            assert_eq!(*fake.ran_with.borrow(), INSTALLER_ARGS, "{case}");
        }
    }

    // Guards against two copies after a good update: the installer opens the new version itself
    // (`--force-run`), so the helper must not open it as well.
    #[test]
    fn a_good_update_is_left_to_the_installer_to_open() {
        for (job, before, after) in [(JOB, "1.6.0.200", "1.6.1.210"), (BETA, "1.6.0.200", "1.6.0.210")] {
            let fake = Fake::new(|| Ok(0), before, after);
            assert!(!update(&job, &fake, &mut |_| {}), "{}", job.version);
            assert!(fake.started.borrow().is_empty(), "{}", job.version);
        }
    }
}
