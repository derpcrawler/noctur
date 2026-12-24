//! The update helper on Windows (`noctur_core::update`). The app copies this program out of the install
//! folder, starts it as
//!
//!     noctur-run.exe update <app's process id> <installer> <app> <new version> <log file>
//!
//! and quits. The helper waits for the app to exit, runs the installer silently and waits for it, and opens
//! the app: the new version, or the current one again when that was not installed. Every step goes to the log
//! file. It must not run from the install folder: the installer closes every program started from there and
//! replaces the files.
//!
//! The steps are kept apart from the Windows calls (`windows.rs`), so that they are tested on any system.

use std::io::Write as _;
use std::time::Duration;

/// Silent, as an update; the installer closes the app if it still runs.
pub const INSTALLER_ARGS: [&str; 2] = ["/S", "--updated"];

/// How long the app may take to quit before the installer runs anyway; it closes the app itself.
const APP_EXIT: Duration = Duration::from_secs(60);

pub trait System {
    /// Whether the process is gone within `timeout`.
    fn wait_exit(&self, pid: u32, timeout: Duration) -> bool;
    /// Runs the installer with the rights of this process, and gives its exit code once it has ended.
    fn install(&self, installer: &str, args: &[&str]) -> Result<u32, String>;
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

/// Runs the steps, and says whether the new version is installed.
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
    let installed = match system.install(job.installer, &INSTALLER_ARGS) {
        Err(problem) => Err(format!("the installer did not start: {problem}")),
        Ok(code @ 1..) => Err(format!("the installer exited with code {code}")),
        // A silent installation that gives up can exit with 0 too.
        Ok(0) => match system.file_version(job.app) {
            Err(problem) => Err(format!("could not read the installed version: {problem}")),
            Ok(version) if !installed(&version, before.as_deref(), job.version) => {
                Err(format!("the installed version is {version}, not {}", job.version))
            }
            Ok(version) => Ok(format!("version {version} installed")),
        },
    };
    let done = installed.is_ok();
    log(installed.unwrap_or_else(|problem| problem));
    log(format!("opening {}", job.app));
    if let Err(problem) = system.start(job.app) {
        log(format!("could not open it: {problem}"));
    }
    done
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
    let done = update(&job, system, &mut log);
    // The installer is not used again either way: a new attempt downloads it again.
    if let Err(e) = std::fs::remove_file(installer)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log(format!("could not remove the installer: {e}"));
    }
    i32::from(!done)
}

/// Away from Windows: nothing to wait for or install.
#[cfg(not(windows))]
pub struct Unsupported;

#[cfg(not(windows))]
impl System for Unsupported {
    fn wait_exit(&self, _pid: u32, _timeout: Duration) -> bool {
        true
    }

    fn install(&self, _installer: &str, _args: &[&str]) -> Result<u32, String> {
        Err("the update helper works on Windows only".into())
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
        result: fn() -> Result<u32, String>,
        /// The app's file version before and after the installer ran.
        versions: RefCell<Vec<&'static str>>,
        ran_with: RefCell<Vec<String>>,
        started: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(result: fn() -> Result<u32, String>, before: &'static str, after: &'static str) -> Fake {
            let versions = RefCell::new(vec![after, before]);
            Fake { result, versions, ran_with: RefCell::default(), started: RefCell::default() }
        }
    }

    impl System for Fake {
        fn wait_exit(&self, _pid: u32, _timeout: Duration) -> bool {
            true
        }

        fn install(&self, _installer: &str, args: &[&str]) -> Result<u32, String> {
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

    // Guards against the user left without Noctur, and without its proxy, after an update that did or did not
    // install: the app has quit already, and only the helper opens it again. And against an update that counts as
    // installed when it is not.
    #[test]
    fn noctur_opens_again_whether_the_update_is_installed_or_not() {
        const OLD: &str = "1.6.0.200";
        let cases: [(&str, Job, Fake, bool); 6] = [
            ("the installer fails", JOB, Fake::new(|| Ok(2), OLD, OLD), false),
            ("the installer gives up and exits with 0", JOB, Fake::new(|| Ok(0), OLD, OLD), false),
            ("the installer does not start", JOB, Fake::new(|| Err("no".into()), OLD, OLD), false),
            // Two betas of 1.6.0 have the same numbers; only the build tells them apart.
            ("the installer gives up between two betas", BETA, Fake::new(|| Ok(0), OLD, OLD), false),
            ("a new version", JOB, Fake::new(|| Ok(0), OLD, "1.6.1.210"), true),
            ("a new beta", BETA, Fake::new(|| Ok(0), OLD, "1.6.0.210"), true),
        ];
        for (case, job, fake, done) in cases {
            assert_eq!(update(&job, &fake, &mut |_| {}), done, "{case}");
            assert_eq!(*fake.started.borrow(), [job.app], "{case}");
            assert_eq!(*fake.ran_with.borrow(), INSTALLER_ARGS, "{case}");
        }
    }
}
