//! One core process, from its start to its exit.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;

use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until, timeout};

use super::log::{Log, MOST_LINE};
use super::supervisor::killed;
use crate::limits::{Limits, StopLimits};

/// The `mihomoCpuPriority` setting, for Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Priority {
    Low,
    BelowNormal,
    #[default]
    Normal,
    AboveNormal,
    High,
    Highest,
}

impl Priority {
    pub fn read(setting: Option<&str>) -> Self {
        match setting {
            Some("PRIORITY_LOW") => Priority::Low,
            Some("PRIORITY_BELOW_NORMAL") => Priority::BelowNormal,
            Some("PRIORITY_ABOVE_NORMAL") => Priority::AboveNormal,
            Some("PRIORITY_HIGH") => Priority::High,
            Some("PRIORITY_HIGHEST") => Priority::Highest,
            _ => Priority::Normal,
        }
    }
}

/// What to run.
#[derive(Debug, Clone)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(&'static str, OsString)>,
    pub priority: Priority,
}

impl Launch {
    /// The process with this environment and nothing of Noctur's own besides what programs need to run.
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args).env_clear().stdin(Stdio::null()).kill_on_drop(true);
        let inherited: &[&str] = if cfg!(windows) {
            &[
                "PATH",
                "SYSTEMROOT",
                "SYSTEMDRIVE",
                "WINDIR",
                "TEMP",
                "TMP",
                "USERPROFILE",
                "HOMEDRIVE",
                "HOMEPATH",
            ]
        } else {
            &["PATH"]
        };
        for name in inherited {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command.envs(self.env.iter().map(|(name, value)| (name, value)));
        #[cfg(windows)]
        {
            const NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(
                NO_WINDOW
                    | match self.priority {
                        Priority::Low => 0x40,
                        Priority::BelowNormal => 0x4000,
                        Priority::Normal => 0x20,
                        Priority::AboveNormal => 0x8000,
                        Priority::High => 0x80,
                        Priority::Highest => 0x100,
                    },
            );
        }
        // Only Windows has this setting.
        #[cfg(not(windows))]
        let _ = self.priority;
        command
    }
}

pub struct CoreProcess {
    child: Child,
    id: u32,
}

impl CoreProcess {
    /// Starts the core. Everything it prints goes to the log, and each line of its standard output to
    /// `on_line`, from the first one to the last.
    pub fn start(
        launch: &Launch,
        log: &Arc<Log>,
        on_line: impl Fn(&str) + Send + 'static,
    ) -> io::Result<Self> {
        let mut child = launch.command().stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let id = child.id().unwrap_or(0);
        if let Some(output) = child.stdout.take() {
            tokio::spawn(read_lines(output, log.clone(), on_line));
        }
        if let Some(errors) = child.stderr.take() {
            tokio::spawn(read_lines(errors, log.clone(), |_| {}));
        }
        Ok(CoreProcess { child, id })
    }

    /// Waits for the process to end by itself. Can be called again after it was cancelled.
    pub async fn exit(&mut self) -> String {
        match self.child.wait().await {
            Ok(status) => describe(status),
            Err(e) => e.to_string(),
        }
    }

    /// Asks the process to end, harder each time: SIGINT, SIGTERM, SIGKILL. Returns when it has ended or
    /// at `give_up`. When `kill` turns true, SIGKILL follows at once.
    pub async fn stop(&mut self, limits: &Limits, kill: &mut watch::Receiver<bool>, log: &Log) {
        let StopLimits { terminate, kill: force, give_up } = limits.stop;
        let start = Instant::now();
        self.signal(Signal::Interrupt);
        let steps = [(terminate, Some(Signal::Terminate)), (force, Some(Signal::Kill)), (give_up, None)];
        for (after, signal) in steps {
            tokio::select! {
                _ = self.child.wait() => return,
                _ = sleep_until(start + after) => {}
                _ = killed(kill) => return self.kill(limits).await,
            }
            match signal {
                Some(signal) => {
                    if matches!(signal, Signal::Kill) {
                        log.note("Manager", &format!("Core {} ignored the stop, killing it", self.id));
                    }
                    self.signal(signal);
                }
                None => log.note("Manager", &format!("Core {} did not exit after SIGKILL", self.id)),
            }
        }
    }

    /// Ends the process at once.
    pub async fn kill(&mut self, limits: &Limits) {
        self.signal(Signal::Kill);
        let _ = timeout(limits.kill, self.child.wait()).await;
    }

    fn signal(&mut self, signal: Signal) {
        // `id` is None once the exit was seen, so a signal never reaches another process that got the
        // same number later.
        #[cfg(unix)]
        if let Some(id) = self.child.id() {
            send_signal(id, signal);
        }
        #[cfg(windows)]
        {
            let _ = signal;
            let _ = self.child.start_kill();
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Signal {
    Interrupt,
    Terminate,
    Kill,
}

#[cfg(unix)]
pub(super) fn send_signal(process: u32, signal: Signal) {
    let number = match signal {
        Signal::Interrupt => libc::SIGINT,
        Signal::Terminate => libc::SIGTERM,
        Signal::Kill => libc::SIGKILL,
    };
    if let Ok(process) = libc::pid_t::try_from(process)
        && process > 0
    {
        // SAFETY: kill takes plain numbers. A process that has ended gives an error, which is fine.
        unsafe { libc::kill(process, number) };
    }
}

#[cfg(windows)]
pub(super) fn send_signal(process: u32, _signal: Signal) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    // SAFETY: the handle is checked before use and closed after it.
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, process);
        if !handle.is_null() {
            TerminateProcess(handle, 1);
            CloseHandle(handle);
        }
    }
}

fn describe(status: ExitStatus) -> String {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return format!("signal {signal}");
    }
    status.code().map_or_else(|| "no code".into(), |code| format!("code {code}"))
}

async fn read_lines(output: impl AsyncRead + Unpin, log: Arc<Log>, on_line: impl Fn(&str)) {
    let mut output = BufReader::new(output);
    let mut line = Vec::new();
    while read_line(&mut output, &mut line).await.is_ok_and(|read| read) {
        log.write(&line);
        on_line(String::from_utf8_lossy(&line).trim_end());
    }
}

/// Reads the next line; false at the end. Of a line longer than the log takes the rest is dropped, so that it
/// neither fills the memory nor passes for a line of its own.
async fn read_line(output: &mut (impl AsyncBufRead + Unpin), line: &mut Vec<u8>) -> io::Result<bool> {
    line.clear();
    loop {
        let part = output.fill_buf().await?;
        if part.is_empty() {
            return Ok(!line.is_empty());
        }
        let end = part.iter().position(|byte| *byte == b'\n');
        let read = end.map_or(part.len(), |end| end + 1);
        let room = (MOST_LINE + 1).saturating_sub(line.len());
        line.extend_from_slice(&part[..read.min(room)]);
        output.consume(read);
        if end.is_some() {
            return Ok(true);
        }
    }
}
