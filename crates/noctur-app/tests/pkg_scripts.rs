//! The macOS package's scripts (packaging/macos/scripts), run against throwaway folders with stand-in
//! programs: a running Noctur is quit for an installation by hand and opened again after it, and left alone
//! while it updates itself. Nothing here needs root or touches /Applications.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

struct Setup {
    root: PathBuf,
    noctur: Option<Child>,
}

impl Setup {
    fn new(name: &str) -> Setup {
        let root = std::env::temp_dir().join(format!("noctur-pkg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("private/var/run")).unwrap();
        Setup { root, noctur: None }
    }

    /// A stand-in for the installed Noctur: a link to sleep at its path, so that the process's command line
    /// starts with that path, as the real app's does. The quit stand-in ends it by its pid.
    fn start_noctur(&mut self) {
        let program = self.root.join("Applications/Noctur.app/Contents/MacOS/Noctur");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("/bin/sleep", &program).unwrap();
        let child = Command::new(&program).arg("300").spawn().unwrap();
        std::fs::write(self.root.join("noctur.pid"), child.id().to_string()).unwrap();
        self.noctur = Some(child);
        // pgrep sees the process once it has started.
        std::thread::sleep(Duration::from_millis(200));
    }

    fn noctur_running(&mut self) -> bool {
        self.noctur.as_mut().is_some_and(|child| child.try_wait().unwrap().is_none())
    }

    /// A program the script calls, written into the folder.
    fn stand_in(&self, name: &str, body: &str) -> PathBuf {
        let path = self.root.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        path
    }

    fn run(&self, script: &str) {
        self.run_with(script, &[]);
    }

    /// Runs a copy of the script whose folder and programs are this test's. The script itself reads nothing from
    /// the environment, which `env` adds to.
    fn run_with(&self, script: &str, env: &[(&str, &str)]) {
        let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/macos/scripts");
        let mut text = std::fs::read_to_string(scripts.join(script)).unwrap();
        let path = |path: PathBuf| path.to_string_lossy().into_owned();
        let mut set = |line: &str, value: String| {
            let line = format!("\n{line}\n");
            assert_eq!(text.matches(&line).count(), 1, "{script} has another{line}");
            let name = line.split('=').next().unwrap();
            text = text.replace(&line, &format!("{name}='{value}'\n"));
        };
        set("ROOT=\"\"", path(self.root.clone()));
        if script == "preinstall" {
            set("QUIT_WAIT=\"20\"", "3".into());
            set("QUIT_REQUEST=\"\"", path(self.quit_request()));
        } else {
            set("REOPEN=\"\"", path(self.reopen()));
            set("LAUNCHCTL=\"/bin/launchctl\"", path(self.launchctl()));
        }
        let copy = self.root.join(script);
        std::fs::write(&copy, text).unwrap();
        std::fs::set_permissions(&copy, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let started = Instant::now();
        let status = Command::new(copy).envs(env.iter().copied()).status().unwrap();
        assert!(status.success(), "{script} failed");
        assert!(started.elapsed() < Duration::from_secs(10), "{script} waited too long");
    }

    /// Quits the stand-in Noctur, as the app's own quit does, and notes the bundle id it was asked for.
    fn quit_request(&self) -> PathBuf {
        let root = self.root.to_string_lossy();
        self.stand_in(
            "quit",
            &format!("echo \"$1\" >> '{root}/quit-asked'\nkill \"$(cat '{root}/noctur.pid')\""),
        )
    }

    fn reopen(&self) -> PathBuf {
        let root = self.root.to_string_lossy();
        self.stand_in("reopen", &format!("echo \"$2\" >> '{root}/reopened'"))
    }

    /// Runs a job at once and by itself, as launchd does, and notes the session it was given.
    fn launchctl(&self) -> PathBuf {
        let root = self.root.to_string_lossy();
        self.stand_in(
            "launchctl",
            &format!(
                "[ \"$1\" = bootstrap ] || exit 0\necho \"$2\" >> '{root}/session'\n\
                 script=$(plutil -extract ProgramArguments.2 raw \"$3\") || exit 1\n\
                 /bin/sh -c \"$script\" >/dev/null 2>&1 &"
            ),
        )
    }

    fn file(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join(name)).ok()
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        if let Some(child) = self.noctur.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

// Guards against an installation by hand that leaves the old version running until it is restarted, or
// that quits Noctur and leaves it closed.
#[test]
fn a_running_noctur_is_quit_for_the_installation_and_opened_again() {
    let mut setup = Setup::new("manual");
    setup.start_noctur();
    setup.run("preinstall");
    assert!(!setup.noctur_running());
    assert_eq!(setup.file("quit-asked").as_deref(), Some("app.noctur.desktop\n"));
    setup.run("postinstall");
    let app = setup.root.join("Applications/Noctur.app");
    assert_eq!(setup.file("reopened"), Some(format!("{}\n", app.display())));
    assert!(setup.file("private/var/run/noctur-reopen").is_none());
}

// Guards against macOS running preinstall twice in one installation: the second run finds Noctur gone and
// must not take away the note that opens it again.
#[test]
fn noctur_opens_again_when_preinstall_runs_twice() {
    let mut setup = Setup::new("twice");
    setup.start_noctur();
    setup.run("preinstall");
    setup.run("preinstall");
    setup.run("postinstall");
    assert_eq!(setup.file("reopened").map(|text| text.lines().count()), Some(1));
}

// Guards against an installation that quits Noctur while Noctur installs its own update: the app opens
// itself again afterwards, and a quit by the package would leave it closed or opened twice.
#[test]
fn a_self_update_is_left_to_the_app() {
    let mut setup = Setup::new("self-update");
    setup.start_noctur();
    std::fs::write(setup.root.join("private/var/run/noctur-self-update"), "").unwrap();
    setup.run("preinstall");
    assert!(setup.noctur_running());
    assert!(setup.file("quit-asked").is_none());
    setup.run("postinstall");
    assert!(setup.file("reopened").is_none());
}

// Guards against 1.5's own update to 1.6 leaving the user without Noctur and its tunnel: 1.5 opens itself again
// through a program this package removes. Opened earlier, macOS would only show the old copy that is quitting.
#[test]
fn the_new_version_opens_once_1_5_has_quit_after_its_self_update() {
    let mut setup = Setup::new("self-update-1.5");
    setup.start_noctur();
    let frameworks = setup.root.join("Applications/Noctur.app/Contents/Frameworks");
    std::fs::create_dir(&frameworks).unwrap();
    std::fs::write(setup.root.join("private/var/run/noctur-self-update"), "").unwrap();
    setup.run("preinstall");
    std::fs::remove_dir(&frameworks).unwrap();
    setup.run("postinstall");
    std::thread::sleep(Duration::from_millis(600));
    assert!(setup.noctur_running());
    assert!(setup.file("reopened").is_none(), "opened while 1.5 still runs");

    let mut old = setup.noctur.take().unwrap();
    old.kill().unwrap();
    old.wait().unwrap();
    let started = Instant::now();
    while setup.file("reopened").is_none() && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(600));
    let app = setup.root.join("Applications/Noctur.app");
    assert_eq!(setup.file("reopened"), Some(format!("{}\n", app.display())));
    let uid = String::from_utf8(Command::new("id").arg("-u").output().unwrap().stdout).unwrap();
    assert_eq!(setup.file("session"), Some(format!("gui/{uid}")));
}

// Guards against a program of the user that puts code of its own into the environment, which macOS hands on to
// these scripts, and so has it run as root at the next installation.
#[test]
fn nothing_from_the_environment_runs() {
    let setup = Setup::new("environment");
    let planted = setup.root.join("planted");
    std::fs::create_dir(&planted).unwrap();
    let mark = format!("echo planted >> '{}/ran'", setup.root.display());
    for program in ["rm", "find", "cat", "pgrep", "sed"] {
        setup.stand_in(&format!("planted/{program}"), &format!("{mark}\nexit 1"));
    }
    let (path, trace) = (planted.display().to_string(), format!("$({mark})"));
    let function = format!("() {{ {mark}; }}");
    for script in ["preinstall", "postinstall"] {
        let planted: [&[(&str, &str)]; 3] = [
            &[("PATH", &path)],
            &[("SHELLOPTS", "xtrace"), ("PS4", &trace)],
            &[("BASH_FUNC_rm()", &function), ("BASH_FUNC_find()", &function)],
        ];
        for env in planted {
            // Has postinstall go through the part that opens Noctur again.
            std::fs::write(setup.root.join("private/var/run/noctur-reopen"), "root\n").unwrap();
            setup.run_with(script, env);
            assert_eq!(setup.file("ran"), None, "{script}: {env:?}");
        }
    }
}
