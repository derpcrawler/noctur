//! Every outside command the library runs, except the core itself, goes through a `Runner`. Tests pass
//! one that records the calls, so no test can change the system's network or ask for a password.

use std::ffi::OsString;
use std::future::Future;
use std::pin::Pin;
use std::process::Stdio;
use std::time::Duration;

/// What a command printed and how it ended.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Output {
    /// The exit code; None when a signal ended the process.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Debug, Clone, thiserror::Error, PartialEq)]
pub enum RunError {
    #[error("{program} could not be started: {reason}")]
    Start { program: String, reason: String },
    #[error("{program} did not finish within {seconds} s")]
    TimedOut { program: String, seconds: u64 },
    #[error("{program} failed (code {code:?}): {message}")]
    Failed { program: String, code: Option<i32>, message: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub program: OsString,
    pub args: Vec<OsString>,
    /// None waits without a limit, for a command that asks the user for a password.
    pub limit: Option<Duration>,
}

impl Command {
    pub fn new<A: Into<OsString>>(program: impl Into<OsString>, args: impl IntoIterator<Item = A>) -> Self {
        Command {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
            limit: Some(Duration::from_secs(30)),
        }
    }

    pub fn limit(mut self, limit: Option<Duration>) -> Self {
        self.limit = limit;
        self
    }

    fn name(&self) -> String {
        self.program.to_string_lossy().into_owned()
    }
}

pub type Running<'a> = Pin<Box<dyn Future<Output = Result<Output, RunError>> + Send + 'a>>;

pub trait Runner: Send + Sync {
    /// Runs a command to its end. An exit code other than 0 is not an error here.
    fn run(&self, command: Command) -> Running<'_>;

    /// Starts a program that goes on after Noctur has exited.
    fn start(&self, command: Command) -> Result<(), RunError>;

    /// Whether a change the library makes without a command goes through: the system proxy on Windows.
    /// A runner that only writes commands down writes this one down too, and says no.
    fn allows(&self, _change: &str) -> bool {
        true
    }
}

impl dyn Runner + '_ {
    /// Runs a command and gives what it printed; an exit code other than 0 is an error.
    pub async fn read(&self, command: Command) -> Result<String, RunError> {
        let program = command.name();
        let output = self.run(command).await?;
        if output.ok() {
            return Ok(output.stdout);
        }
        let message = if output.stderr.trim().is_empty() { &output.stdout } else { &output.stderr };
        Err(RunError::Failed { program, code: output.code, message: message.trim().to_owned() })
    }
}

/// Runs commands for real.
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, command: Command) -> Running<'_> {
        Box::pin(async move {
            let program = command.name();
            let mut process = tokio::process::Command::new(&command.program);
            process
                .args(&command.args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            hide_console(&mut process);
            let finished = process.output();
            let result = match command.limit {
                Some(limit) => tokio::time::timeout(limit, finished)
                    .await
                    .map_err(|_| RunError::TimedOut { program: program.clone(), seconds: limit.as_secs() })?,
                None => finished.await,
            };
            let output = result.map_err(|e| RunError::Start { program, reason: e.to_string() })?;
            Ok(Output {
                code: output.status.code(),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            })
        })
    }

    fn start(&self, command: Command) -> Result<(), RunError> {
        let mut process = std::process::Command::new(&command.program);
        process.args(&command.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // Out of this app's group, so nothing that ends the app ends it too.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut process, 0);
        #[cfg(windows)]
        {
            const DETACHED: u32 = 0x0000_0008;
            const NEW_GROUP: u32 = 0x0000_0200;
            std::os::windows::process::CommandExt::creation_flags(&mut process, DETACHED | NEW_GROUP);
        }
        let started = process.spawn().map(drop);
        started.map_err(|e| RunError::Start { program: command.name(), reason: e.to_string() })
    }
}

/// Keeps Windows from opening a console window for a command.
pub(crate) fn hide_console(_process: &mut tokio::process::Command) {
    #[cfg(windows)]
    _process.creation_flags(0x0800_0000);
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    // Guards against a command that hangs blocking the action that waits for it, and against a
    // failed command counting as a success.
    #[tokio::test]
    async fn limits_and_failures_are_reported() {
        let runner: &dyn Runner = &SystemRunner;
        let hung = Command::new("/bin/sleep", ["5"]).limit(Some(Duration::from_millis(50)));
        assert!(matches!(runner.read(hung).await, Err(RunError::TimedOut { .. })));
        let failed = runner.read(Command::new("/bin/sh", ["-c", "echo why >&2; exit 4"])).await;
        assert!(matches!(failed, Err(RunError::Failed { code: Some(4), message, .. }) if message == "why"));
        let missing = runner.read(Command::new("/nonexistent/tool", [""; 0])).await;
        assert!(matches!(missing, Err(RunError::Start { .. })));
        assert_eq!(runner.read(Command::new("/bin/echo", ["hi"])).await.unwrap(), "hi\n");
    }
}
