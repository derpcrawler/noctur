//! The local web server for the PAC script, which tells the system per address whether to use the proxy.

use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

use crate::task::Task;

const FIRST_PORT: u16 = 10_000;
/// How long a client may take to ask for the script and read it. A browser takes milliseconds.
const CLIENT_TIME: Duration = Duration::from_secs(2);
/// Clients served at once. More wait for their turn, so that they cannot use up the app's open files.
const CLIENTS: usize = 16;
/// The length of the unguessable part of the address, in hexadecimal digits.
const SECRET: usize = 32;

/// The script System Proxy serves in PAC mode until the user writes another. Without DIRECT a closed port gives
/// an error, as in manual mode. The first line also tells a script the user changed from `OLD_DEFAULT`.
pub const DEFAULT_SCRIPT: &str = "
// To go past the proxy while it is down, add DIRECT; after the last port.
function FindProxyForURL(url, host) {
  return \"PROXY 127.0.0.1:%mixed-port%; SOCKS5 127.0.0.1:%mixed-port%;\";
}
";

/// The default script of 1.5, which saving the System Proxy page writes into the settings.
const OLD_DEFAULT: &str = "
function FindProxyForURL(url, host) {
  return \"PROXY 127.0.0.1:%mixed-port%; SOCKS5 127.0.0.1:%mixed-port%; DIRECT;\";
}
";

/// Whether the user never changed this saved script.
pub(crate) fn is_old_default(script: &str) -> bool {
    script.trim() == OLD_DEFAULT.trim()
}

/// The user's script or the default one, with the proxy's port for `%mixed-port%`.
pub(super) fn script(own: Option<&str>, proxy_port: u16) -> String {
    own.unwrap_or(DEFAULT_SCRIPT).replace("%mixed-port%", &proxy_port.to_string())
}

/// Serves the script until it is dropped.
pub(super) struct PacServer {
    host: String,
    script: String,
    address: SocketAddr,
    path: String,
    /// The proxy's port the script names.
    pub proxy_port: u16,
    _task: Task,
}

impl PacServer {
    /// Starts on the first free port from 10000 on.
    pub async fn start(host: &str, script: String, proxy_port: u16) -> io::Result<Self> {
        Self::start_for(host, script, proxy_port, CLIENT_TIME).await
    }

    /// The same, letting a client go after `client_time`.
    async fn start_for(
        host: &str,
        script: String,
        proxy_port: u16,
        client_time: Duration,
    ) -> io::Result<Self> {
        let path = format!("/{}/pac", secret()?);
        let (listener, address) = listen(host).await?;
        let expected = format!("GET {path} ");
        let answer = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/x-ns-proxy-autoconfig\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{script}",
            script.len()
        );
        let task = Task::spawn(async move {
            // They end with the server.
            let mut clients = JoinSet::new();
            loop {
                while clients.try_join_next().is_some() {}
                if clients.len() >= CLIENTS {
                    clients.join_next().await;
                }
                let Ok((stream, _)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                // A client that sends or reads nothing is let go, so it cannot keep a task and a socket.
                let client = serve(stream, expected.clone(), answer.clone());
                clients.spawn(tokio::time::timeout(client_time, client));
            }
        });
        Ok(PacServer { host: host.to_owned(), script, address, path, proxy_port, _task: task })
    }

    /// Whether this server has this script for this host, so that its address can stay.
    pub fn serves(&self, host: &str, script: &str) -> bool {
        self.host == host && self.script == script
    }

    pub fn url(&self) -> String {
        format!("http://{}{}", self.address, self.path)
    }
}

/// Gives the script to a request for its path, and to no other: every web page can send requests here.
async fn serve(mut stream: TcpStream, expected: String, answer: String) {
    let mut request = Vec::new();
    // To the end of the request, since closing with a part of it unread can take the answer back.
    while !request.windows(4).any(|end| end == b"\r\n\r\n") && request.len() < 16 * 1024 {
        match stream.read_buf(&mut request).await {
            Ok(read) if read > 0 => {}
            _ => return,
        }
    }
    let known = request.starts_with(expected.as_bytes());
    let not_found = "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    let _ = stream.write_all(if known { &answer } else { not_found }.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn secret() -> io::Result<String> {
    let mut bytes = [0u8; SECRET / 2];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Listens on one address of the host. The system is given that address and not the name, which can stand for
/// others too, where another program could answer.
async fn listen(host: &str) -> io::Result<(TcpListener, SocketAddr)> {
    let first = tokio::net::lookup_host((host, FIRST_PORT)).await?.next();
    let mut address = first.ok_or(io::ErrorKind::AddrNotAvailable)?;
    loop {
        match TcpListener::bind(address).await {
            Ok(listener) => return Ok((listener, address)),
            Err(e) if e.kind() == io::ErrorKind::AddrInUse && address.port() < u16::MAX => {
                address.set_port(address.port() + 1);
            }
            Err(e) => return Err(e),
        }
    }
}

/// Whether `url` is one a `PacServer` could have, or one that 1.5 on this host could have.
pub(super) fn is_address(url: &str, host: &str) -> bool {
    let Some((address, path)) = url.strip_prefix("http://").and_then(|rest| rest.split_once('/')) else {
        return false;
    };
    let port = match path.strip_suffix("/pac") {
        Some(secret) if secret.len() == SECRET && secret.bytes().all(|b| b.is_ascii_hexdigit()) => {
            address.parse::<SocketAddr>().ok().map(|address| address.port())
        }
        None if path == "pac" => {
            address.strip_prefix(host).and_then(|rest| rest.strip_prefix(':')?.parse().ok())
        }
        _ => None,
    };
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
        let client_time = Duration::from_millis(200);
        let server = PacServer::start_for("127.0.0.1", script(None, 7890), 7890, client_time).await.unwrap();
        let mut client = TcpStream::connect(server.address).await.unwrap();
        let mut read = Vec::new();
        let closed = tokio::time::timeout(client_time * 25, client.read_to_end(&mut read)).await;
        assert!(matches!(closed, Ok(Ok(0))), "{closed:?}");
    }

    async fn ask(address: SocketAddr, path: &str) -> String {
        let mut client = TcpStream::connect(address).await.unwrap();
        // In two parts, as a slow client sends it.
        client.write_all(format!("GET {path} HTTP/1.1\r\n").as_bytes()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        client.write_all(b"Host: x\r\n\r\n").await.unwrap();
        let mut answer = String::new();
        client.read_to_string(&mut answer).await.unwrap();
        answer
    }

    // Guards against a web page that reads the user's proxy rules and port from here, and against a system that
    // is refused the script.
    #[tokio::test]
    async fn only_the_address_given_out_has_the_script() {
        let server = PacServer::start("127.0.0.1", script(None, 7890), 7890).await.unwrap();
        let path = server.path.clone();
        assert!(ask(server.address, &path).await.contains("PROXY 127.0.0.1:7890;"));
        for other in ["/", "/pac", "/00000000000000000000000000000000/pac", &format!("{path}/x")] {
            let answer = ask(server.address, other).await;
            assert!(answer.starts_with("HTTP/1.1 404") && !answer.contains("7890"), "{other}: {answer}");
        }
    }

    // Guards against clients without a request that use up the app's open files, so that not even the system
    // proxy can be switched off, and against a server that serves nobody after them.
    #[tokio::test]
    async fn a_crowd_of_silent_clients_is_limited() {
        let client_time = Duration::from_millis(300);
        let server = PacServer::start_for("127.0.0.1", script(None, 7890), 7890, client_time).await.unwrap();
        let mut crowd = Vec::new();
        for _ in 0..CLIENTS * 2 {
            crowd.push(TcpStream::connect(server.address).await.unwrap());
        }
        // Those that were served are closed; those that wait their turn are not.
        tokio::time::sleep(client_time + client_time / 2).await;
        let closed = crowd.iter().filter(|c| matches!(c.try_read(&mut [0]), Ok(0))).count();
        assert_eq!(closed, CLIENTS);
        assert!(ask(server.address, &server.path).await.contains("7890"));
    }

    // Guards against an address of an earlier Noctur left in the system, and against another app's taken for ours.
    #[test]
    fn addresses_of_noctur_are_known() {
        let ours = format!("http://127.0.0.1:10001/{}/pac", secret().unwrap());
        for url in [ours.as_str(), "http://localhost:10000/pac"] {
            assert!(is_address(url, "localhost"), "{url}");
        }
        let others = [
            "http://127.0.0.1:33331/commands/pac",
            "http://127.0.0.1:80/pac",
            "http://proxy.example.com/pac",
        ];
        for url in others {
            assert!(!is_address(url, "127.0.0.1"), "{url}");
        }
    }
}
