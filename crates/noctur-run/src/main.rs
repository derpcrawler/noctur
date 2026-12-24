//! `noctur-run.exe`: Noctur's launcher on Windows, and its update helper.
//!
//! The launcher: the scheduled task `noctur-run` runs it with the highest rights and the app's path, so the
//! app starts as administrator without a prompt (TUN needs it):
//!
//!     noctur-run.exe <app> [<argument file>]
//!
//! The app writes its own arguments to the argument file before it runs the task, one a line, and the
//! launcher passes them on. The file lies in the data folder, which any program of the user can write, and the
//! app it reaches runs as administrator: so only the two arguments that need nothing more are passed, the
//! number of the copy to wait for and a link of Noctur's own schemes, which the app shows and asks about before
//! it acts. For the same reason the launcher only reads the file and never deletes it: a link in place of the
//! folder would have it delete another one, as administrator. The app writes when it asked, and the launcher
//! passes on nothing that is older than a minute.
//!
//! The update helper: `noctur-run.exe update ...` (`update.rs`).
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
#[path = "../../noctur-core/src/platform/environment.rs"]
mod environment;
mod update;
#[cfg(windows)]
mod windows;

fn main() {
    // SAFETY: the program has started no thread.
    #[cfg(windows)]
    unsafe {
        environment::clean();
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("update") {
        std::process::exit(update::run_update(&args[1..], &system()));
    }
    if let Err(problem) = launch(&args) {
        show_error(&problem);
        std::process::exit(1);
    }
}

/// Starts the app with the arguments from the argument file.
fn launch(args: &[String]) -> Result<(), String> {
    let (app, file) = match args {
        [app] => (app, None),
        [app, file] => (app, Some(std::path::PathBuf::from(file))),
        _ => {
            return Err(format!(
                "Expected the app's path, and perhaps a file of arguments; got {} arguments.",
                args.len()
            ));
        }
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let args = file.map(|file| read_arguments(&file, now.as_secs())).unwrap_or_default();
    std::process::Command::new(app)
        .args(&args)
        .spawn()
        .map(drop)
        .map_err(|e| format!("Could not start {app}\n{e}\nTry starting Noctur as administrator."))
}

/// How long after the app asked its arguments are passed on, in seconds.
const FRESH: u64 = 60;

/// The app's arguments, one a line, as far as they may be passed. None from an earlier run: the autostart task
/// runs the same launcher, and must not pass on an old link.
fn read_arguments(file: &std::path::Path, now: u64) -> Vec<String> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let asked =
        text.lines().find_map(|line| line.trim().strip_prefix("--noctur-asked=")?.parse::<u64>().ok());
    if asked.is_none_or(|asked| now.abs_diff(asked) > FRESH) {
        return Vec::new();
    }
    text.lines().map(str::trim).filter(|line| passed_on(line)).map(String::from).collect()
}

/// "--noctur-after-pid=<number>", or a link of the schemes the app asks about (noctur_core::deep_link).
fn passed_on(argument: &str) -> bool {
    let after = argument.strip_prefix("--noctur-after-pid=");
    let link = ["noctur://", "clash://", "mihomo://"].iter().any(|scheme| argument.starts_with(scheme));
    after.is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())) || link
}

#[cfg(windows)]
fn system() -> windows::WindowsSystem {
    windows::WindowsSystem
}

#[cfg(windows)]
fn show_error(problem: &str) {
    windows::message_box(problem);
}

/// Away from Windows this program only builds, so that its tests run everywhere.
#[cfg(not(windows))]
fn system() -> update::Unsupported {
    update::Unsupported
}

#[cfg(not(windows))]
fn show_error(problem: &str) {
    eprintln!("{problem}");
}

#[cfg(test)]
mod tests {
    use super::read_arguments;

    // Guards against the arguments reaching the app as one: the new copy would not see the number of the
    // copy to wait for, find that copy still running, hand over to it and quit, leaving no Noctur. And
    // against a link passed on again at the next login, by the autostart task.
    #[test]
    fn the_arguments_arrive_one_by_one_and_not_later() {
        let file = std::env::temp_dir().join(format!("noctur-run-param-{}.txt", std::process::id()));
        let lines = "--noctur-asked=1000\n--noctur-after-pid=42\nnoctur://install-config?url=x\n";
        std::fs::write(&file, lines).unwrap();
        assert_eq!(read_arguments(&file, 1002), ["--noctur-after-pid=42", "noctur://install-config?url=x"]);
        assert!(read_arguments(&file, 1100).is_empty());
        assert!(file.exists(), "the launcher deletes a file as administrator");
        std::fs::write(&file, "--noctur-after-pid=42\n").unwrap();
        assert!(read_arguments(&file, 1002).is_empty());
        let _ = std::fs::remove_file(&file);
    }

    // Guards against a program of the user, which can write the file in the data folder, having the app
    // that runs as administrator read a file or act on a flag: an import of any file without a question
    // ("--profile"), or anything else the app reads at start.
    #[test]
    fn only_the_copy_to_wait_for_and_links_are_passed() {
        let file = std::env::temp_dir().join(format!("noctur-run-guard-{}.txt", std::process::id()));
        let lines = [
            "--noctur-asked=1000",
            "--profile",
            r"C:\Windows\System32\config\SAM",
            "--renew-tasks",
            "--noctur-after-pid=1; calc",
            "file:///C:/secret.yaml",
            "--noctur-after-pid=7",
            "clash://install-config?url=https://example.com/sub",
        ];
        std::fs::write(&file, lines.join("\n")).unwrap();
        assert_eq!(
            read_arguments(&file, 1000),
            ["--noctur-after-pid=7", "clash://install-config?url=https://example.com/sub"]
        );
    }
}
