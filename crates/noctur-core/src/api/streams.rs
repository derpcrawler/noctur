//! The core's live streams: traffic, memory, connections and the log.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::StreamExt;
use serde::de::DeserializeOwned;
use tokio_tungstenite::tungstenite::Message;

use super::types::{Connections, LogLine, Memory, Traffic};
use crate::config::LogLevel;
use crate::task::Task;

/// Attempts to connect again after a stream ended. A message starts the count anew.
const ATTEMPTS: u32 = 10;
const PAUSE: Duration = Duration::from_millis(100);
/// The shortest time between two connection lists. Each one is drawn as a whole.
const SHORTEST_INTERVAL_MS: u64 = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum Stream {
    Traffic(Traffic),
    Memory(Memory),
    Connections(Connections),
    Log(LogLine),
}

type Sink = Arc<dyn Fn(Stream) + Send + Sync>;

/// The running streams. Nothing arrives from one after it was stopped.
pub struct Streams {
    endpoint: PathBuf,
    sink: Sink,
    running: Mutex<Running>,
}

#[derive(Default)]
struct Running {
    fixed: Vec<Task>,
    connections: Option<Task>,
    log: Option<(LogLevel, Task)>,
}

impl Streams {
    pub fn new(endpoint: &Path, sink: impl Fn(Stream) + Send + Sync + 'static) -> Self {
        Streams { endpoint: endpoint.into(), sink: Arc::new(sink), running: Mutex::default() }
    }

    pub fn start(&self, level: LogLevel, interval_ms: u64) {
        let mut running = self.running();
        running.fixed =
            vec![self.open("/traffic".into(), Stream::Traffic), self.open("/memory".into(), Stream::Memory)];
        running.connections = Some(self.open_connections(interval_ms));
        running.log = Some((level, self.open_log(level)));
    }

    pub fn stop(&self) {
        *self.running() = Running::default();
    }

    /// Follows a new log level, when the log is being read.
    pub fn set_log_level(&self, level: LogLevel) {
        let mut running = self.running();
        if running.log.as_ref().is_some_and(|(current, _)| *current != level) {
            running.log = Some((level, self.open_log(level)));
        }
    }

    /// Follows a new interval between two connection lists.
    pub fn set_interval(&self, interval_ms: u64) {
        let mut running = self.running();
        if running.connections.is_some() {
            running.connections = Some(self.open_connections(interval_ms));
        }
    }

    fn running(&self) -> std::sync::MutexGuard<'_, Running> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn open_connections(&self, interval_ms: u64) -> Task {
        let interval = interval_ms.max(SHORTEST_INTERVAL_MS);
        self.open(format!("/connections?interval={interval}"), Stream::Connections)
    }

    fn open_log(&self, level: LogLevel) -> Task {
        self.open(format!("/logs?level={}", level.name()), Stream::Log)
    }

    fn open<T: DeserializeOwned + Send + 'static>(
        &self,
        route: String,
        wrap: impl Fn(T) -> Stream + Send + Sync + 'static,
    ) -> Task {
        let (endpoint, sink) = (self.endpoint.clone(), self.sink.clone());
        Task::spawn(async move {
            let mut attempts = ATTEMPTS;
            loop {
                let received = follow(&endpoint, &route, |message| sink(wrap(message))).await;
                attempts = if received { ATTEMPTS } else { attempts.saturating_sub(1) };
                if attempts == 0 {
                    return;
                }
                tokio::time::sleep(PAUSE).await;
            }
        })
    }
}

/// Reads one stream to its end; true when at least one message came.
async fn follow<T: DeserializeOwned>(endpoint: &Path, route: &str, on_message: impl Fn(T)) -> bool {
    let Ok(connection) = connect(endpoint).await else { return false };
    let opened = tokio_tungstenite::client_async(format!("ws://localhost{route}"), connection).await;
    let Ok((mut socket, _)) = opened else { return false };
    let mut received = false;
    while let Some(Ok(message)) = socket.next().await {
        if let Message::Text(text) = message {
            received = true;
            if let Ok(value) = serde_json::from_str(&text) {
                on_message(value);
            }
        }
    }
    received
}

#[cfg(unix)]
async fn connect(endpoint: &Path) -> std::io::Result<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(endpoint).await
}

#[cfg(windows)]
async fn connect(endpoint: &Path) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    tokio::net::windows::named_pipe::ClientOptions::new().open(endpoint)
}
