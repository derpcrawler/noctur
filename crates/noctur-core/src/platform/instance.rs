//! One copy of Noctur per data folder. The first one holds a lock on a file and listens on a socket (a
//! named pipe on Windows). A second one hands over the link it was opened with and quits.
//!
//! Claim the instance before `Noctur::open`, since a second copy must not touch the settings.

use std::fs::{File, TryLockError};
use std::io;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

use crate::paths::{Locations, Paths};
use crate::task::Task;

/// How long a second copy tries to reach the first, which may still be starting.
const REACH_ATTEMPTS: u32 = 50;
const REACH_PAUSE: Duration = Duration::from_millis(100);
const EXCHANGE_LIMIT: Duration = Duration::from_secs(5);
const LONGEST_LINK: u32 = 64 * 1024;

pub enum Instance {
    First(First),
    /// Another copy runs and has been told. This one has to quit.
    Second,
}

/// Keeps the claim until it is dropped.
pub struct First {
    /// A message for each later copy: the link it was opened with, or an empty text, which only asks for
    /// the window.
    pub opened: mpsc::UnboundedReceiver<String>,
    _listener: Task,
    _lock: File,
}

impl Instance {
    /// `link` is the link this copy was opened with.
    pub async fn claim(at: &Locations, link: Option<&str>) -> io::Result<Instance> {
        let paths = Paths::prepare(at.clone())?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(paths.data().join("instance.lock"))?;
        let mut attempts = REACH_ATTEMPTS;
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => return Err(e),
            }
            // A copy that is still starting does not answer yet, and one that is quitting not any more;
            // the lock is free soon then.
            match hand_over(&paths, link.unwrap_or_default()).await {
                Ok(()) => return Ok(Instance::Second),
                Err(e) if attempts == 0 => return Err(e),
                Err(_) => attempts -= 1,
            }
            tokio::time::sleep(REACH_PAUSE).await;
        }
        let (send, opened) = mpsc::unbounded_channel();
        let _listener = listen(&paths, send)?;
        Ok(Instance::First(First { opened, _listener, _lock: lock }))
    }
}

/// Sends the link to the first copy and waits until it says that it has it.
async fn hand_over(paths: &Paths, link: &str) -> io::Result<()> {
    let exchange = async {
        let mut connection = connect(paths).await?;
        connection.write_u32(u32::try_from(link.len()).map_err(io::Error::other)?).await?;
        connection.write_all(link.as_bytes()).await?;
        connection.read_u8().await.map(drop)
    };
    tokio::time::timeout(EXCHANGE_LIMIT, exchange).await.map_err(io::Error::other)?
}

async fn receive(mut connection: impl AsyncRead + AsyncWrite + Unpin, opened: mpsc::UnboundedSender<String>) {
    let exchange = async {
        let length = connection.read_u32().await?;
        let mut link = vec![0; length.min(LONGEST_LINK) as usize];
        connection.read_exact(&mut link).await?;
        let _ = opened.send(String::from_utf8_lossy(&link).into_owned());
        connection.write_u8(1).await?;
        connection.flush().await
    };
    // A copy that breaks off tries again by itself.
    let _ = tokio::time::timeout(EXCHANGE_LIMIT, exchange).await;
}

#[cfg(unix)]
async fn connect(paths: &Paths) -> io::Result<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(paths.app_endpoint()).await
}

#[cfg(unix)]
fn listen(paths: &Paths, opened: mpsc::UnboundedSender<String>) -> io::Result<Task> {
    let endpoint = paths.app_endpoint();
    // Left by a run that was killed. The lock says that nobody uses it.
    crate::files::remove_if_present(&endpoint)?;
    let listener = tokio::net::UnixListener::bind(endpoint)?;
    Ok(Task::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((connection, _)) => drop(tokio::spawn(receive(connection, opened.clone()))),
                Err(_) => tokio::time::sleep(REACH_PAUSE).await,
            }
        }
    }))
}

#[cfg(windows)]
async fn connect(paths: &Paths) -> io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    tokio::net::windows::named_pipe::ClientOptions::new().open(paths.app_endpoint())
}

#[cfg(windows)]
fn listen(paths: &Paths, opened: mpsc::UnboundedSender<String>) -> io::Result<Task> {
    use tokio::net::windows::named_pipe::ServerOptions;
    let name = paths.app_endpoint();
    let mut server = ServerOptions::new().first_pipe_instance(true).create(&name)?;
    Ok(Task::spawn(async move {
        loop {
            let connected = server.connect().await;
            // The next copy needs a pipe of its own before this one is served.
            let next = loop {
                match ServerOptions::new().create(&name) {
                    Ok(next) => break next,
                    Err(_) => tokio::time::sleep(REACH_PAUSE).await,
                }
            };
            let connection = std::mem::replace(&mut server, next);
            if connected.is_ok() {
                tokio::spawn(receive(connection, opened.clone()));
            }
        }
    }))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    // Guards against two copies writing the same settings, a link that gets lost because the app was open
    // already, and an app that cannot start after it was killed.
    #[tokio::test]
    async fn a_second_copy_hands_over_and_quits() {
        let dir = tempfile::Builder::new().prefix("n").tempdir_in("/tmp").unwrap();
        let at = Locations {
            name: "noctur-test".into(),
            data: dir.path().join("data"),
            resources: dir.path().into(),
            downloaded_cores: dir.path().into(),
            executable: dir.path().join("app"),
            temporary: dir.path().into(),
            tasks: dir.path().into(),
        };
        let Instance::First(mut first) = Instance::claim(&at, None).await.unwrap() else { panic!() };
        let link = "clash://install-config?url=https%3A%2F%2Fexample.com&name=Мой";
        assert!(matches!(Instance::claim(&at, Some(link)).await.unwrap(), Instance::Second));
        assert_eq!(first.opened.recv().await.as_deref(), Some(link));
        assert!(matches!(Instance::claim(&at, None).await.unwrap(), Instance::Second));
        assert_eq!(first.opened.recv().await.as_deref(), Some(""));
        drop(first);
        assert!(matches!(Instance::claim(&at, None).await.unwrap(), Instance::First(_)));
    }
}
