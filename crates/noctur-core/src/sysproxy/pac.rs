//! The local web server for the PAC script, which tells the system per address whether to use the proxy.

use std::io;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::task::Task;

const FIRST_PORT: u16 = 10_000;
/// How long a client may take to ask for the script and read it. A browser takes milliseconds.
const CLIENT_TIME: std::time::Duration = std::time::Duration::from_secs(5);

/// The script System Proxy serves in PAC mode until the user writes another.
pub const DEFAULT_SCRIPT: &str = "
function FindProxyForURL(url, host) {
  return \"PROXY 127.0.0.1:%mixed-port%; SOCKS5 127.0.0.1:%mixed-port%; DIRECT;\";
}
";

/// Serves the script until it is dropped.
pub struct PacServer {
    host: String,
    port: u16,
    /// The proxy's port the script names.
    pub proxy_port: u16,
    _task: Task,
}

impl PacServer {
    /// Starts on the first free port from 10000 on. `%mixed-port%` in the script becomes the proxy's port.
    pub async fn start(host: &str, script: Option<&str>, proxy_port: u16) -> io::Result<Self> {
        Self::start_for(host, script, proxy_port, CLIENT_TIME).await
    }

    /// The same, letting a client go after `client_time`.
    async fn start_for(
        host: &str,
        script: Option<&str>,
        proxy_port: u16,
        client_time: std::time::Duration,
    ) -> io::Result<Self> {
        let script = script.unwrap_or(DEFAULT_SCRIPT).replace("%mixed-port%", &proxy_port.to_string());
        let (listener, port) = listen(host).await?;
        let answer = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/x-ns-proxy-autoconfig\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{script}",
            script.len()
        );
        let task = Task::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    continue;
                };
                let answer = answer.clone();
                // A client that sends or reads nothing is let go, so it cannot keep a task and a socket.
                tokio::spawn(tokio::time::timeout(client_time, async move {
                    // The script is the answer to every request, so the request only has to have come.
                    let mut request = [0; 2048];
                    let _ = stream.read(&mut request).await;
                    let _ = stream.write_all(answer.as_bytes()).await;
                    let _ = stream.shutdown().await;
                }));
            }
        });
        Ok(PacServer { host: host.to_owned(), port, proxy_port, _task: task })
    }

    pub fn url(&self) -> String {
        format!("http://{}:{}/pac", self.host, self.port)
    }
}

async fn listen(host: &str) -> io::Result<(TcpListener, u16)> {
    let mut port = FIRST_PORT;
    loop {
        match TcpListener::bind((host, port)).await {
            Ok(listener) => return Ok((listener, port)),
            Err(e) if e.kind() == io::ErrorKind::AddrInUse && port < u16::MAX => port += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Whether `url` is one a `PacServer` on this host could have.
pub(super) fn is_address(url: &str, host: &str) -> bool {
    let port = url
        .strip_prefix("http://")
        .and_then(|rest| rest.strip_prefix(host))
        .and_then(|rest| rest.strip_prefix(':'))
        .and_then(|rest| rest.strip_suffix("/pac"))
        .and_then(|port| port.parse::<u16>().ok());
    port.is_some_and(|port| port >= FIRST_PORT)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a local client that connects and sends nothing keeping its task and socket for as
    // long as it likes: enough of them use up the app's open files. In real time, with a short time for the
    // client: with tokio's paused clock the test's own limit could come before the server had accepted the
    // connection and started the client's time, under load.
    #[tokio::test]
    async fn a_silent_client_is_let_go() {
        let client_time = std::time::Duration::from_millis(200);
        let server = PacServer::start_for("127.0.0.1", None, 7890, client_time).await.unwrap();
        let mut client = tokio::net::TcpStream::connect(("127.0.0.1", server.port)).await.unwrap();
        let mut read = Vec::new();
        let closed = tokio::time::timeout(client_time * 25, client.read_to_end(&mut read)).await;
        assert!(matches!(closed, Ok(Ok(0))), "{closed:?}");
    }
}
