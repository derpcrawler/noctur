//! The one task that owns the core process. Every start, stop and restart is a command to it, so two of
//! them can never overlap and leave a core nobody stops.
//!
//! A new command ends a start that is still under way. After a crash the core is started again, up to a
//! number of times; a core that keeps crashing then stays stopped.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::Instant;

use super::launch::Prepared;
use super::process::CoreProcess;
use super::providers::ProviderWait;
use super::tun_check::Ticket;
use crate::config::LogLevel;
use crate::error::Error;
use crate::noctur::{Noctur, lock};

/// Ends when the core's providers have started and its TUN was checked.
pub type Ready = oneshot::Receiver<Result<(), Error>>;

enum Command {
    /// The running core goes on until the new config has passed its check.
    Start {
        reply: oneshot::Sender<Result<Ready, Error>>,
    },
    Stop {
        reply: oneshot::Sender<()>,
    },
    /// The core has crashed.
    Recover,
}

/// Sends commands to the task.
pub struct Supervisor {
    commands: mpsc::UnboundedSender<Command>,
    kill: watch::Sender<bool>,
    running: watch::Receiver<bool>,
    /// The work folder the core was last started in.
    folder: Arc<Mutex<PathBuf>>,
}

impl Supervisor {
    pub fn start(noctur: Weak<Noctur>) -> Self {
        let (commands, receive) = mpsc::unbounded_channel();
        let (kill, killed) = watch::channel(false);
        let (set_running, running) = watch::channel(false);
        let folder = Arc::default();
        let worker = Worker {
            noctur,
            commands: receive,
            kill: killed,
            running: set_running,
            folder: Arc::clone(&folder),
            next: None,
            core: None,
            crashes: VecDeque::new(),
        };
        tokio::spawn(worker.run());
        Supervisor { commands, kill, running, folder }
    }

    /// Returns once the core's API listens.
    pub async fn start_core(&self) -> Result<Ready, Error> {
        let (reply, answer) = oneshot::channel();
        let _ = self.commands.send(Command::Start { reply });
        answer.await.unwrap_or(Err(Error::ShuttingDown))
    }

    pub async fn stop_core(&self) {
        let (reply, answer) = oneshot::channel();
        let _ = self.commands.send(Command::Stop { reply });
        let _ = answer.await;
    }

    /// Kills the core at once, also while it is being stopped. Nothing starts afterwards.
    pub fn kill_core(&self) {
        let _ = self.kill.send(true);
    }

    pub fn is_running(&self) -> bool {
        *self.running.borrow()
    }

    /// Whether the core was started in this work folder. mihomo keeps its folder until it ends.
    pub fn started_in(&self, folder: &Path) -> bool {
        *lock(&self.folder) == folder
    }

    pub async fn stopped(&self) {
        let _ = self.running.clone().wait_for(|running| !running).await;
    }
}

struct Worker {
    noctur: Weak<Noctur>,
    commands: mpsc::UnboundedReceiver<Command>,
    kill: watch::Receiver<bool>,
    running: watch::Sender<bool>,
    folder: Arc<Mutex<PathBuf>>,
    /// A command to carry out before the ones in the channel.
    next: Option<Command>,
    core: Option<CoreProcess>,
    crashes: VecDeque<Instant>,
}

impl Worker {
    async fn run(mut self) {
        loop {
            let command = match self.next.take() {
                Some(command) => command,
                None => tokio::select! {
                    command = self.commands.recv() => match command {
                        Some(command) => command,
                        None => return,
                    },
                    exit = exit_of(&mut self.core) => {
                        if let Some(noctur) = self.noctur.upgrade() {
                            self.core_exited(&noctur, &exit);
                        }
                        continue;
                    }
                    _ = killed(&mut self.kill) => {
                        if let (Some(core), Some(noctur)) = (&mut self.core, self.noctur.upgrade()) {
                            core.kill(&noctur.limits).await;
                        }
                        self.core = None;
                        self.running.send_replace(false);
                        return;
                    }
                },
            };
            let Some(noctur) = self.noctur.upgrade() else { return };
            match command {
                Command::Start { reply } => {
                    self.crashes.clear();
                    let _ = reply.send(self.start(&noctur).await);
                }
                Command::Stop { reply } => {
                    self.stop(&noctur).await;
                    let _ = reply.send(());
                }
                Command::Recover => self.recover(&noctur).await,
            }
        }
    }

    async fn start(&mut self, noctur: &Arc<Noctur>) -> Result<Ready, Error> {
        if noctur.is_shutting_down() {
            return Err(Error::ShuttingDown);
        }
        let Prepared { launch, folder, providers, log_level } = tokio::select! {
            prepared = noctur.prepare_start() => prepared?,
            command = self.commands.recv() => return self.overtaken(command),
        };
        self.stop(noctur).await;
        if noctur.is_shutting_down() {
            return Err(Error::ShuttingDown);
        }

        if let Some(generated) = noctur.generated() {
            noctur.before_port_opens(&generated).await;
        }
        // No core runs now that could have one of the files open.
        #[cfg(target_os = "macos")]
        if !crate::platform::tun_rights::has_rights(&launch.program)
            && let Err(e) = crate::platform::root_files::take_over(&folder)
        {
            noctur.log.note("Manager", &format!("Files of the core with rights stay root's: {e}"));
        }
        let wait = noctur.providers.expect(providers);
        let ticket = noctur.tun_check.begin();
        let (seen, controller) = oneshot::channel();
        let on_line = watch_lines(noctur, seen);
        let core = CoreProcess::start(&launch, &noctur.log, on_line)
            .map_err(|e| Error::CoreNotStarted(e.to_string()))?;
        *lock(&self.folder) = folder;
        let core = self.core.insert(core);
        self.running.send_replace(true);

        tokio::select! {
            listening = wait_for_controller(noctur, controller) => {
                if let Err(e) = listening {
                    // A core whose API never answers is of no use, and would be taken for a running one.
                    self.stop(noctur).await;
                    return Err(e);
                }
            }
            exit = core.exit() => {
                self.core_exited(noctur, &exit);
                return Err(Error::CoreExited(exit));
            }
            command = self.commands.recv() => {
                // Nobody has been told of this core, so it does not go on when the newer start is refused.
                self.stop(noctur).await;
                return self.overtaken(command);
            }
        }
        noctur.core_listens(log_level);
        Ok(finish_start(noctur, wait, ticket, log_level))
    }

    /// Leaves the start for a newer command, which is carried out next.
    fn overtaken(&mut self, command: Option<Command>) -> Result<Ready, Error> {
        self.next = command;
        Err(Error::Overtaken)
    }

    async fn stop(&mut self, noctur: &Noctur) {
        noctur.streams.stop();
        noctur.providers.end_all(&Error::Overtaken);
        if let Some(mut core) = self.core.take() {
            core.stop(&noctur.limits, &mut self.kill, &noctur.log).await;
            self.running.send_replace(false);
        }
    }

    fn core_exited(&mut self, noctur: &Noctur, exit: &str) {
        self.core = None;
        self.running.send_replace(false);
        noctur.log.note("Manager", &format!("Core exited: {exit}"));
        noctur.streams.stop();
        noctur.providers.end_all(&Error::CoreExited(exit.to_owned()));

        let now = Instant::now();
        self.crashes.retain(|at| now.duration_since(*at) < noctur.limits.crash_window);
        self.crashes.push_back(now);
        if self.crashes.len() > noctur.limits.crashes {
            noctur.log.note("Manager", "The core keeps exiting, not starting it again");
            if let Some(noctur) = self.noctur.upgrade() {
                noctur.core_given_up(Error::CoreExited(exit.to_owned()));
            }
        } else if !noctur.is_shutting_down() {
            self.next = Some(Command::Recover);
        }
    }

    async fn recover(&mut self, noctur: &Arc<Noctur>) {
        noctur.log.note("Manager", "Starting the core again");
        match self.start(noctur).await {
            // The first start, which failed, has taken the system proxy back.
            Ok(_) => {
                let noctur = noctur.clone();
                tokio::spawn(async move { noctur.proxy_follows_core(true).await });
            }
            // Another exit has planned the next attempt, or given up, already.
            Err(Error::CoreExited(_) | Error::Overtaken | Error::ShuttingDown) => {}
            Err(e) => {
                noctur.log.note("Manager", &format!("Starting the core again failed: {e}"));
                noctur.core_given_up(e);
            }
        }
    }
}

/// Ends when the core has to go at once.
pub(super) async fn killed(kill: &mut watch::Receiver<bool>) {
    if kill.wait_for(|kill| *kill).await.is_err() {
        // Noctur itself is gone; the end of its commands ends the worker.
        std::future::pending().await
    }
}

async fn exit_of(core: &mut Option<CoreProcess>) -> String {
    match core {
        Some(core) => core.exit().await,
        None => std::future::pending().await,
    }
}

/// What to do with each line the core prints. `seen` gets the first line about the API.
fn watch_lines(
    noctur: &Arc<Noctur>,
    seen: oneshot::Sender<Result<(), Error>>,
) -> impl Fn(&str) + Send + use<> {
    const LISTENS: &str =
        if cfg!(windows) { "RESTful API pipe listening at" } else { "RESTful API unix listening at" };
    const FAILED: &str = if cfg!(windows) {
        "External controller pipe listen error"
    } else {
        "External controller unix listen error"
    };
    let noctur = Arc::downgrade(noctur);
    let seen = std::sync::Mutex::new(Some(seen));
    move |line| {
        let api = if line.contains(LISTENS) {
            Some(Ok(()))
        } else if line.contains(FAILED) {
            Some(Err(Error::CoreNotListening(line.to_owned())))
        } else {
            None
        };
        if let Some(result) = api
            && let Some(seen) = seen.lock().ok().and_then(|mut seen| seen.take())
        {
            let _ = seen.send(result);
        }
        if let Some(noctur) = noctur.upgrade() {
            noctur.read_tun_line(line);
            noctur.read_port_line(line);
            noctur.providers.read(line);
        }
    }
}

async fn wait_for_controller(
    noctur: &Noctur,
    controller: oneshot::Receiver<Result<(), Error>>,
) -> Result<(), Error> {
    match tokio::time::timeout(noctur.limits.controller, controller).await {
        Ok(Ok(result)) => result,
        // The output ended without the line, or the time is up.
        Ok(Err(_)) | Err(_) => noctur.wait_for_api().await,
    }
}

/// The part of a start that does not hold up other commands.
fn finish_start(noctur: &Arc<Noctur>, wait: ProviderWait, ticket: Ticket, level: LogLevel) -> Ready {
    let (done, ready) = oneshot::channel();
    let noctur = noctur.clone();
    tokio::spawn(async move {
        let result = async {
            noctur.providers_ready(wait).await?;
            // Before the profile's log level, which can hide the core's reason.
            noctur.check_tun(ticket).await;
            noctur.apply_log_level(level).await;
            Ok(())
        }
        .await;
        if let Err(e) = &result {
            noctur.log.note("Manager", &format!("Core not ready: {e}"));
        }
        let _ = done.send(result);
    });
    ready
}
