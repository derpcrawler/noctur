//! A stand-in for mihomo. The tests start it as a real process, so starting, stopping and crashing are
//! tested with real processes and signals, without a TUN or any other change to the system.
//!
//! It takes mihomo's arguments and is steered by files in the folder `control` next to the path it was
//! started from:
//! - `script.json`: read at start (`Script`).
//! - `say`: lines added here while it runs are printed as log lines.
//! - `api.json`: answers per request, read for every request: `{"GET /version": {"status": 500}}`.
//! - `events`: what it was asked to do, one JSON object per line, written by the fake core.

#[cfg(not(unix))]
fn main() {}

#[cfg(unix)]
#[path = "../tests/it/http.rs"]
mod http;

#[cfg(unix)]
#[tokio::main]
async fn main() {
    unix::main().await
}

#[cfg(unix)]
mod unix {
    use std::collections::HashMap;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use futures_util::{SinkExt, StreamExt};
    use serde::Deserialize;
    use serde_json::{Value, json};
    use tokio::net::{UnixListener, UnixStream};
    use tokio::signal::unix::{SignalKind, signal};
    use tokio_tungstenite::WebSocketStream;
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
    use tokio_tungstenite::tungstenite::protocol::Role;

    use super::http::{Request, Response, read_request, write_response};

    #[derive(Deserialize)]
    #[serde(default)]
    struct Script {
        version: String,
        /// What `-t` prints and its exit code; `check_hangs` never ends it.
        check_output: String,
        check_code: i32,
        check_hangs: bool,
        /// Lines printed at start, before and after the API listens.
        before: Vec<String>,
        after: Vec<String>,
        /// Whether the API listens and says so.
        listen: bool,
        announce: bool,
        /// Signals that do nothing: "INT", "TERM".
        ignore: Vec<String>,
        /// Time between a signal and the exit.
        exit_delay_ms: u64,
        /// Ends by itself with code 1 after this long.
        crash_after_ms: Option<u64>,
    }

    impl Default for Script {
        fn default() -> Self {
            Script {
                version: "v1.19.35".into(),
                check_output: String::new(),
                check_code: 0,
                check_hangs: false,
                before: Vec::new(),
                after: vec!["level=info msg=\"Start initial compatible provider default\"".into()],
                listen: true,
                announce: true,
                ignore: Vec::new(),
                exit_delay_ms: 0,
                crash_after_ms: None,
            }
        }
    }

    #[derive(Deserialize, Default, Clone)]
    #[serde(default)]
    struct Answer {
        status: Option<u16>,
        body: Option<Value>,
        delay_ms: u64,
        /// For a stream: the messages to send, then whether to close it.
        messages: Vec<Value>,
        close: bool,
    }

    fn note(control: &Path, event: Value) {
        let mut line = event.to_string();
        line.push('\n');
        if let Ok(mut file) =
            std::fs::OpenOptions::new().create(true).append(true).open(control.join("events"))
        {
            let _ = file.write_all(line.as_bytes());
        }
    }

    fn value_of(args: &[String], name: &str) -> Option<String> {
        args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
    }

    pub async fn main() {
        let args: Vec<String> = std::env::args().collect();
        let control = Path::new(&args[0]).parent().unwrap().join("control");
        let script: Script = std::fs::read_to_string(control.join("script.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();

        if args.iter().any(|a| a == "-v") {
            println!("Mihomo Meta {} darwin arm64 with go1.26 Thu Jan  1 00:00:00 UTC 2026", script.version);
            return;
        }
        if args.iter().any(|a| a == "-t") {
            note(&control, json!({"event": "check", "args": &args[1..]}));
            if script.check_hangs {
                std::future::pending::<()>().await;
            }
            print!("{}", script.check_output);
            std::process::exit(script.check_code);
        }

        let env: HashMap<String, String> = std::env::vars().collect();
        note(&control, json!({"event": "start", "pid": std::process::id(), "args": &args[1..], "env": env}));
        script.before.iter().for_each(|line| say(line));

        let mut interrupt = signal(SignalKind::interrupt()).unwrap();
        let mut terminate = signal(SignalKind::terminate()).unwrap();

        if script.listen {
            let path = PathBuf::from(value_of(&args, "-ext-ctl-unix").expect("a socket path"));
            let _ = std::fs::remove_file(&path);
            match UnixListener::bind(&path) {
                Ok(listener) => {
                    tokio::spawn(serve(listener, control.clone()));
                    if script.announce {
                        say(&format!("level=info msg=\"RESTful API unix listening at: {}\"", path.display()));
                    }
                }
                Err(e) => say(&format!("level=error msg=\"External controller unix listen error: {e}\"")),
            }
        }
        script.after.iter().for_each(|line| say(line));
        tokio::spawn(repeat_said(control.join("say")));

        let crash = async {
            match script.crash_after_ms {
                Some(ms) => tokio::time::sleep(Duration::from_millis(ms)).await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(crash);
        loop {
            let name = tokio::select! {
                _ = interrupt.recv() => "INT",
                _ = terminate.recv() => "TERM",
                _ = &mut crash => std::process::exit(1),
            };
            note(&control, json!({"event": "signal", "name": name, "pid": std::process::id()}));
            if !script.ignore.iter().any(|s| s == name) {
                tokio::time::sleep(Duration::from_millis(script.exit_delay_ms)).await;
                note(&control, json!({"event": "exit", "pid": std::process::id()}));
                std::process::exit(0);
            }
        }
    }

    fn say(line: &str) {
        println!("{line}");
        let _ = std::io::stdout().flush();
    }

    /// Prints what is added to `path` after the start.
    async fn repeat_said(path: PathBuf) {
        let mut done = std::fs::read(&path).map(|text| text.len()).unwrap_or(0);
        loop {
            if let Ok(text) = std::fs::read(&path)
                && text.len() > done
            {
                print!("{}", String::from_utf8_lossy(&text[done..]));
                let _ = std::io::stdout().flush();
                done = text.len();
            }
            if !path.parent().is_some_and(Path::exists) {
                // The test is over.
                std::process::exit(0);
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    async fn serve(listener: UnixListener, control: PathBuf) {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(connection(stream, control.clone()));
        }
    }

    fn answer(control: &Path, key: &str) -> Option<Answer> {
        let text = std::fs::read_to_string(control.join("api.json")).ok()?;
        serde_json::from_str::<HashMap<String, Answer>>(&text).ok()?.get(key).cloned()
    }

    async fn connection(mut stream: UnixStream, control: PathBuf) {
        while let Some(request) = read_request(&mut stream).await {
            let key = format!("{} {}", request.method, request.path());
            let answer = answer(&control, &key);
            let body = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
            note(
                &control,
                json!({"event": "request", "method": request.method, "target": request.target, "body": body}),
            );
            if request.header("upgrade").is_some() {
                return stream_messages(stream, &request, answer.unwrap_or_default()).await;
            }
            let (status, body) = match &answer {
                Some(a) => {
                    tokio::time::sleep(Duration::from_millis(a.delay_ms)).await;
                    (a.status.unwrap_or(200), a.body.clone().unwrap_or_else(|| default_body(&request)))
                }
                None => (200, default_body(&request)),
            };
            let bytes = if body.is_null() { Vec::new() } else { body.to_string().into_bytes() };
            let status = if bytes.is_empty() && status == 200 { 204 } else { status };
            write_response(
                &mut stream,
                Response::new(status, bytes).header("content-type", "application/json"),
            )
            .await;
        }
    }

    fn default_body(request: &Request) -> Value {
        match (request.method.as_str(), request.path()) {
            ("GET", "/version") => json!({"meta": true, "version": "v1.19.35"}),
            ("GET", "/proxies") => json!({"proxies": {}}),
            ("GET", "/providers/proxies" | "/providers/rules") => json!({"providers": {}}),
            ("GET", "/rules") => json!({"rules": []}),
            ("GET", "/connections") => json!({"downloadTotal": 0, "uploadTotal": 0, "connections": null}),
            ("GET", _) => json!({}),
            _ => Value::Null,
        }
    }

    async fn stream_messages(mut stream: UnixStream, request: &Request, answer: Answer) {
        let key = derive_accept_key(request.header("sec-websocket-key").unwrap_or_default().as_bytes());
        write_response(
            &mut stream,
            Response::new(101, "")
                .header("connection", "Upgrade")
                .header("upgrade", "websocket")
                .header("sec-websocket-accept", key),
        )
        .await;
        let mut socket = WebSocketStream::from_raw_socket(stream, Role::Server, None).await;
        for message in answer.messages {
            let _ = socket.send(Message::text(message.to_string())).await;
        }
        if answer.close {
            let _ = socket.close(None).await;
            return;
        }
        while let Some(Ok(_)) = socket.next().await {}
    }
}
