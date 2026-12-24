//! The fake core as the tests see it: a folder laid out like the app's resources, with the fake core's
//! program in the core's place and the files that steer it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use noctur_core::limits::{Limits, StopLimits};
use noctur_core::paths::Locations;
use noctur_core::{Event, Noctur, Options};
use serde_json::{Value, json};
use tokio::sync::broadcast::Receiver;

pub struct Fake {
    dir: tempfile::TempDir,
}

impl Fake {
    pub fn new() -> Self {
        // Short, since the path of a Unix socket is limited.
        let dir = tempfile::Builder::new().prefix("n").tempdir_in("/tmp").unwrap();
        let fake = Fake { dir };
        std::fs::create_dir_all(fake.control()).unwrap();
        std::fs::create_dir_all(fake.resources().join("files")).unwrap();
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-core"), fake.program()).unwrap();
        fake
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn resources(&self) -> PathBuf {
        self.path().join("resources")
    }

    pub fn program(&self) -> PathBuf {
        self.resources().join("sidecar/mihomo")
    }

    fn control(&self) -> PathBuf {
        self.resources().join("sidecar/control")
    }

    fn write(&self, name: &str, text: &str) {
        // Renamed into place, since the fake core may be reading it.
        let temporary = self.control().join(format!("{name}.new"));
        std::fs::write(&temporary, text).unwrap();
        std::fs::rename(temporary, self.control().join(name)).unwrap();
    }

    /// How the next fake core behaves (`Script` in fake-core/main.rs).
    pub fn script(&self, script: Value) {
        self.write("script.json", &script.to_string());
    }

    /// What the API answers from now on.
    pub fn answers(&self, answers: Value) {
        self.write("api.json", &answers.to_string());
    }

    /// Has the running core print a log line.
    pub fn say(&self, line: &str) {
        use std::io::Write;
        let path = self.control().join("say");
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        file.write_all(format!("{line}\n").as_bytes()).unwrap();
    }

    pub fn events(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.control().join("events")).unwrap_or_default();
        text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
    }

    pub fn count(&self, matches: impl Fn(&Value) -> bool) -> usize {
        self.events().iter().filter(|event| matches(event)).count()
    }

    /// Requests as "METHOD target".
    pub fn requests(&self) -> Vec<String> {
        let text = |e: &Value| format!("{} {}", e["method"].as_str().unwrap(), e["target"].as_str().unwrap());
        self.events().iter().filter(|e| e["event"] == "request").map(text).collect()
    }

    /// Starts the fake core by itself, for tests of the API alone.
    pub async fn start(&self) -> (tokio::process::Child, PathBuf) {
        let socket = self.path().join("core.sock");
        let child = tokio::process::Command::new(self.program())
            .args(["-d", "/nonexistent", "-ext-ctl-unix"])
            .arg(&socket)
            .stdout(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        eventually("the fake core listens", || listens(&socket)).await;
        (child, socket)
    }
}

impl Fake {
    pub fn data(&self) -> PathBuf {
        self.path().join("data")
    }

    /// Options with a data folder of this test's own and short waits.
    pub fn options(&self) -> Options {
        let ms = Duration::from_millis;
        Options {
            runner: super::mac::Mac::new(&[]),
            limits: Limits {
                check: ms(3000),
                controller: ms(5000),
                providers: ms(5000),
                api_attempts: 3,
                api_pause: ms(10),
                stop: StopLimits { terminate: ms(200), kill: ms(400), give_up: ms(3000) },
                crashes: 3,
                crash_window: ms(60_000),
                tun_retry: ms(30),
                typing: ms(150),
                offline_retry: ms(50),
                wake_pause: ms(30),
                wake_network: ms(500),
                network_check: Some(ms(30)),
                first_update_check: ms(30),
                update_check: ms(30),
                update_pauses: [ms(30); 3],
                shutdown: ms(300),
                kill: ms(2000),
            },
            ..Options::new(
                Locations {
                    name: "noctur-test".into(),
                    data: self.data(),
                    resources: self.resources(),
                    downloaded_cores: self.path().join("cores"),
                    executable: self.path().join("Noctur.app/Contents/MacOS/Noctur"),
                    temporary: self.path().into(),
                    tasks: self.path().join("tasks"),
                },
                "1.6.0",
            )
        }
    }

    pub fn write_data(&self, name: &str, text: &str) {
        let path = self.data().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub async fn open(&self) -> std::sync::Arc<Noctur> {
        Noctur::open(self.options()).await.unwrap()
    }

    /// Process numbers of every core started so far.
    pub fn started(&self) -> Vec<i32> {
        self.events().iter().filter(|e| is("start")(e)).map(|e| e["pid"].as_i64().unwrap() as i32).collect()
    }

    /// How many of the started cores still run.
    pub fn alive(&self) -> usize {
        self.started().iter().filter(|pid| unsafe { libc::kill(**pid, 0) } == 0).count()
    }

    /// The configs the core was told to reload.
    pub fn reloads(&self) -> usize {
        self.requests().iter().filter(|r| r.starts_with("PUT /configs")).count()
    }
}

/// Waits for an event that `pick` accepts; fails after ten seconds.
pub async fn next_event<T>(events: &mut Receiver<Event>, pick: impl Fn(&Event) -> Option<T>) -> T {
    let found = async {
        loop {
            if let Some(found) = pick(&events.recv().await.unwrap()) {
                return found;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), found).await.expect("the event did not come")
}

/// Takes the events that have come so far.
pub fn seen(events: &mut Receiver<Event>) -> Vec<Event> {
    std::iter::from_fn(|| events.try_recv().ok()).collect()
}

/// Waits until `check` holds; fails after ten seconds.
pub async fn eventually(what: &str, check: impl Fn() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < Duration::from_secs(10), "did not happen: {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

pub fn is(event: &str) -> impl Fn(&Value) -> bool {
    move |value| value["event"] == json!(event)
}

pub fn listens(socket: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(socket).is_ok()
}
