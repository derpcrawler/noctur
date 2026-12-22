//! Running something with administrator rights. The system asks the user each time.

use crate::error::Error;
use crate::noctur::Noctur;
use crate::run::{Command, Runner};

/// Text as one word of a shell command.
pub fn sh_word(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Text as a string of AppleScript.
pub fn apple_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', r"\\").replace('"', "\\\""))
}

/// Text as a string of PowerShell.
pub fn powershell_string(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Text as one argument of a Windows command line, quoted the way Windows programs split their line.
pub fn windows_arg(text: &str) -> String {
    if !text.is_empty() && !text.contains([' ', '\t', '"']) {
        return text.to_owned();
    }
    let mut out = String::from('"');
    let mut slashes = 0;
    for c in text.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        // Backslashes count as such only before a quote, where each is doubled and the quote escaped.
        let doubled = if c == '"' { slashes * 2 + 1 } else { slashes };
        out.push_str(&"\\".repeat(doubled));
        out.push(c);
        slashes = 0;
    }
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}

/// Windows: the code a script exits with when the user declines the administrator prompt; it is
/// Windows' own ERROR_CANCELLED.
const CANCELLED: i32 = 1223;

/// Windows: a PowerShell command that asks for administrator rights, made to exit with `CANCELLED` when
/// the user declines, and to fail with its own message otherwise.
pub fn declined_is_cancelled(command: &str) -> String {
    format!(
        "try {{ {command} }} catch {{ $e = $_.Exception; while ($e) {{ if ($e.NativeErrorCode -eq {CANCELLED}) \
         {{ exit {CANCELLED} }}; $e = $e.InnerException }}; throw }}"
    )
}

/// Windows: the PowerShell command that runs `program` as administrator and waits for it. Start-Process
/// joins a list of arguments with spaces and quotes none, so they go as one line, each quoted.
pub fn elevated_run(program: &str, args: &[&str]) -> String {
    let line: Vec<String> = args.iter().map(|arg| windows_arg(arg)).collect();
    declined_is_cancelled(&format!(
        "$p = Start-Process -FilePath {} -ArgumentList {} -Verb RunAs -WindowStyle Hidden -PassThru -Wait \
         -ErrorAction Stop; exit $p.ExitCode",
        powershell_string(program),
        powershell_string(&line.join(" "))
    ))
}

/// The AppleScript that runs a shell script, as root after a password prompt when `admin` is set.
pub fn apple_script(shell: &str, admin: bool) -> String {
    let command = apple_string(&format!("/bin/sh -c {}", sh_word(shell)));
    let rights = if admin { " with administrator privileges" } else { "" };
    format!("do shell script {command}{rights}")
}

/// Why a script did not run to its end.
#[derive(Debug, Clone, PartialEq)]
pub enum AdminProblem {
    /// The user closed the password prompt.
    Declined,
    Failed {
        code: Option<i32>,
        message: String,
    },
}

impl From<AdminProblem> for Error {
    fn from(problem: AdminProblem) -> Self {
        match problem {
            AdminProblem::Declined => Error::Declined,
            AdminProblem::Failed { message, .. } => Error::System(message),
        }
    }
}

/// Linux: runs a shell script as root, after polkit has asked for a password.
#[cfg(target_os = "linux")]
pub(crate) async fn run_as_root(runner: &dyn Runner, shell: &str) -> Result<(), AdminProblem> {
    /// pkexec's own codes: the user closed the prompt, and the user may not or nothing could ask.
    const CLOSED: i32 = 126;
    const REFUSED: i32 = 127;
    // No time limit: the user may take long to type the password.
    let command = Command::new("pkexec", ["/bin/sh", "-c", shell]).limit(None);
    let output = runner.run(command).await;
    let output = output.map_err(|e| AdminProblem::Failed { code: None, message: e.to_string() })?;
    match output.code {
        Some(0) => Ok(()),
        Some(CLOSED) => Err(AdminProblem::Declined),
        // The script's own message, or pkexec's.
        code => Err(AdminProblem::Failed {
            code: code.filter(|code| *code != REFUSED),
            message: output.stderr.trim().to_owned(),
        }),
    }
}

/// macOS: runs a shell script as root.
#[cfg(not(target_os = "linux"))]
pub(crate) async fn run_as_root(runner: &dyn Runner, shell: &str) -> Result<(), AdminProblem> {
    // No time limit: the user may take long to type the password.
    let command = Command::new("/usr/bin/osascript", ["-e", &apple_script(shell, true)]).limit(None);
    let failed = |code, message| AdminProblem::Failed { code, message };
    let output = runner.run(command).await.map_err(|e| failed(None, e.to_string()))?;
    if output.ok() {
        return Ok(());
    }
    let message = output.stderr.trim().to_owned();
    // osascript ends its message with the code: the script's own, or -128 for a closed prompt. macOS can
    // print lines of its own around it.
    let code_in = |line: &str| line.trim_end().strip_suffix(')')?.rsplit_once('(')?.1.parse().ok();
    let code = message.lines().rev().find_map(code_in);
    if code == Some(-128) { Err(AdminProblem::Declined) } else { Err(failed(code, message)) }
}

/// Windows: whether this program runs as administrator.
pub async fn is_administrator(runner: &dyn Runner) -> bool {
    let limit = Some(std::time::Duration::from_secs(5));
    runner.read(Command::new("net", ["session"]).limit(limit)).await.is_ok()
}

/// Runs a PowerShell script. A script that asked for administrator rights and was declined gives
/// `Declined`; see `declined_is_cancelled`.
pub(super) async fn powershell(runner: &dyn Runner, script: &str) -> Result<(), Error> {
    let args = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script];
    match runner.read(Command::new("powershell.exe", args).limit(None)).await {
        Ok(_) => Ok(()),
        Err(crate::run::RunError::Failed { code: Some(CANCELLED), .. }) => Err(Error::Declined),
        Err(e) => Err(e.into()),
    }
}

impl Noctur {
    /// Windows: whether the app runs as administrator.
    pub async fn is_administrator(&self) -> bool {
        is_administrator(&*self.runner).await
    }

    /// Windows: runs a program as administrator and waits for it. The user is asked unless the app has
    /// these rights already.
    #[cfg_attr(target_os = "linux", expect(dead_code))]
    pub(crate) async fn run_as_administrator(&self, program: &str, args: &[&str]) -> Result<(), Error> {
        if self.is_administrator().await {
            self.runner.read(Command::new(program, args)).await?;
            return Ok(());
        }
        self.powershell(&elevated_run(program, args)).await
    }

    pub(super) async fn powershell(&self, script: &str) -> Result<(), Error> {
        powershell(&*self.runner, script).await
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::run::SystemRunner;

    // Guards against a path with quotes, spaces or backslashes that ends the command early, and so runs
    // the rest of the path as root.
    #[tokio::test]
    async fn a_script_arrives_whole() {
        let odd = "it's \"a\" \\ $(echo no) `no`\nfolder";
        let shell = format!("printf %s {}", sh_word(odd));
        let runner: &dyn Runner = &SystemRunner;
        let script = apple_script(&shell, false);
        let printed = runner.read(Command::new("/usr/bin/osascript", ["-e", &script])).await.unwrap();
        // osascript writes line breaks as the old Mac did.
        assert_eq!(printed.trim_end().replace('\r', "\n"), odd);
    }
}
