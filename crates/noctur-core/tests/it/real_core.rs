//! Checks against the real mihomo, run by hand:
//! `NOCTUR_REAL_CORE=/path/to/mihomo cargo test --test it -- --ignored real_core`.
//! They open no TUN, set no system proxy and need no root.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use noctur_core::api::Stream;
use noctur_core::profile::NewSubscription;
use noctur_core::{Error, Event};

use super::fake::{Fake, eventually, next_event};
use super::http::Response;
use super::mac::Mac;
use super::server::Server;

fn real_core() -> PathBuf {
    std::env::var_os("NOCTUR_REAL_CORE").expect("NOCTUR_REAL_CORE names the mihomo to test with").into()
}

// Guards against generating a file that Noctur reads back but mihomo refuses.
#[test]
#[ignore = "needs the real mihomo"]
fn real_core_accepts_the_configs() {
    for (name, config) in super::config::generated_cases() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.yaml");
        std::fs::write(&file, config).unwrap();
        let output = Command::new(real_core())
            .args(["-t", "-f"])
            .arg(&file)
            .arg("-d")
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{name}: {}", String::from_utf8_lossy(&output.stdout));
    }
}

const PROFILE: &str = "
mixed-port: 17897
log-level: warning
proxies:
  - {name: 'DE/1 \u{1F1E9}\u{1F1EA}', type: socks5, server: 127.0.0.1, port: 1}
  - {name: 'NL \"2\"', type: socks5, server: 127.0.0.1, port: 2}
proxy-groups:
  - {name: Fast, type: url-test, hidden: true, url: 'http://127.0.0.1:1', interval: 0, proxies: ['DE/1 \u{1F1E9}\u{1F1EA}']}
  - {name: Main, type: select, use: [sub], proxies: [Fast, 'NL \"2\"', DIRECT]}
proxy-providers:
  sub: {type: file, path: ./servers.yaml}
rule-providers:
  'a \"b\" \u{200D}\u{1F1E9}': {type: inline, behavior: domain, payload: [example.com]}
rules:
  - MATCH,Main
";

// Guards against what the fake core cannot show: another text in the log, another answer of the API, a config
// mihomo takes in its check and not in a reload, or a new password it does not ask for. System Proxy is on, so the
// port opens, but the system's settings are the ones in memory. All traffic stays on this computer.
#[tokio::test]
#[ignore = "needs the real mihomo"]
async fn real_core_runs_under_the_library() {
    let fake = Fake::new();
    std::fs::remove_file(fake.program()).unwrap();
    std::fs::copy(real_core(), fake.program()).unwrap();
    fake.write_data("config.yaml", "sysProxy: {enable: true}\nmainSwitchMode: sysproxy\nproxyMode: false\n");
    let from_sub = "proxies: [{name: From provider, type: socks5, server: 127.0.0.1, port: 3}]\n";
    fake.write_data("work/servers.yaml", from_sub);
    let server = Server::start(|request| match request.path() {
        "/sub" => Response::new(200, PROFILE),
        "/bad" => Response::new(200, "proxies: [{name: a, type: nonsense}]\n"),
        _ => Response::new(200, "hello"),
    })
    .await;
    let subscription =
        |path: &str| NewSubscription { url: format!("{}{path}", server.address), ..Default::default() };

    let mac = Mac::new(&["Wi-Fi"]);
    let mut options = fake.options();
    options.runner = mac.clone();
    options.limits = Default::default();
    let noctur = noctur_core::Noctur::open(options).await.unwrap();
    let mut live = noctur.live();
    let ready = tokio::time::timeout(Duration::from_secs(5), noctur.start_core().await.unwrap()).await;
    ready.expect("the providers line of the empty profile").unwrap().unwrap();

    let mut events = noctur.events();
    noctur.add_subscription(subscription("/sub")).await.unwrap();
    let before_the_limit = tokio::time::timeout(
        Duration::from_secs(5),
        next_event(&mut events, |e| (*e == Event::ProvidersReady).then_some(())),
    );
    before_the_limit.await.expect("the lines of both providers");
    let mut found = None;
    for _ in 0..50 {
        let groups = noctur.groups().await.unwrap();
        if groups.iter().any(|g| g.members.iter().any(|m| m.proxy.name == "From provider")) {
            found = Some(groups);
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let groups = found.expect("the provider's server in its group");
    assert_eq!(groups.len(), 1);
    let names: Vec<_> = groups[0].members.iter().map(|m| m.proxy.name.as_str()).collect();
    assert_eq!(names, ["Fast", "NL \"2\"", "DIRECT", "From provider"]);
    assert_eq!(groups[0].members[0].route_end.as_ref().unwrap().name, "DE/1 \u{1F1E9}\u{1F1EA}");

    noctur.connect().await.unwrap();
    assert_eq!(mac.on().len(), 3);
    noctur.select_proxy("Main", "DIRECT").await.unwrap();
    let http = noctur_core::http::client(Some(17897)).unwrap();
    let page = http.get(format!("{}/page", server.address)).send().await.unwrap().text().await.unwrap();
    assert_eq!(page, "hello");
    assert!(noctur.test_proxy("DE/1 \u{1F1E9}\u{1F1EA}", None, Some("http://127.0.0.1:1")).await.is_err());

    // A password that is typed while the core runs. This computer needs one too here.
    let users = "authentication: ['a:b']\nskip-auth-prefixes: []\n";
    noctur.change_core_settings(&noctur_core::yaml::parse_map(users).unwrap()).await.unwrap();
    noctur.reload_after_typing().await.unwrap();
    let http = noctur_core::http::client(Some(17897)).unwrap();
    let refused = http.get(format!("{}/page", server.address)).send().await.unwrap();
    assert_eq!(refused.status(), 407);

    let (mut traffic, mut connections) = (false, false);
    while !(traffic && connections) {
        match tokio::time::timeout(Duration::from_secs(5), live.recv()).await.expect("the live streams") {
            Ok(Stream::Traffic(_)) => traffic = true,
            Ok(Stream::Connections(list)) => connections |= list.download_total > 0,
            _ => {}
        }
    }

    let refused = noctur.add_subscription(subscription("/bad")).await;
    assert!(matches!(&refused, Err(Error::ProfileRejected(why)) if why.contains("nonsense")), "{refused:?}");
    assert!(noctur.api().version().await.is_ok());

    noctur.restart_core().await.unwrap();
    let begin = std::time::Instant::now();
    noctur.shut_down().await;
    assert!(begin.elapsed() < Duration::from_secs(2), "{:?}", begin.elapsed());
    assert!(mac.on().is_empty());
    eventually("the port closes", || std::net::TcpStream::connect("127.0.0.1:17897").is_err()).await;
    let log = std::fs::read_dir(fake.data().join("logs")).unwrap().next().unwrap().unwrap().path();
    assert!(!std::fs::read_to_string(log).unwrap().contains("Core not ready"));
}

// Guards against a chosen server that is forgotten at each start after the core's rights were taken back: mihomo keeps
// it in a file that the core with rights made as root. A file without the right to write stands for it.
#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "needs the real mihomo"]
async fn real_core_remembers_the_server_without_its_rights() {
    let fake = Fake::new();
    std::fs::remove_file(fake.program()).unwrap();
    std::fs::copy(real_core(), fake.program()).unwrap();
    fake.write_data(
        "profiles/default.yaml",
        "proxy-groups: [{name: Main, type: select, proxies: [REJECT, DIRECT]}]\nrules: ['MATCH,Main']\n",
    );
    let mut options = fake.options();
    options.limits = Default::default();
    let noctur = noctur_core::Noctur::open(options).await.unwrap();
    noctur.start_core().await.unwrap().await.unwrap().unwrap();
    noctur.stop_core().await;
    let cache = fake.data().join("work/cache.db");
    std::fs::set_permissions(&cache, std::os::unix::fs::PermissionsExt::from_mode(0o444)).unwrap();

    noctur.start_core().await.unwrap().await.unwrap().unwrap();
    noctur.select_proxy("Main", "DIRECT").await.unwrap();
    noctur.stop_core().await;
    noctur.start_core().await.unwrap().await.unwrap().unwrap();
    let groups = noctur.groups().await.unwrap();
    assert_eq!(groups[0].proxy.now, "DIRECT");
    noctur.shut_down().await;
}

// Guards against another text or answer when the core's port is taken, with which Noctur would show "Connected"
// and send the system to the program that has it.
#[tokio::test]
#[ignore = "needs the real mihomo"]
async fn real_core_without_its_port_is_not_connected() {
    for allow_lan in [false, true] {
        let other = std::net::TcpListener::bind("127.0.0.1:17899").unwrap();
        let fake = Fake::new();
        std::fs::remove_file(fake.program()).unwrap();
        std::fs::copy(real_core(), fake.program()).unwrap();
        fake.write_data(
            "config.yaml",
            "sysProxy: {enable: true}\nmainSwitchMode: sysproxy\nproxyMode: true\n",
        );
        fake.write_data("mihomo.yaml", &format!("allow-lan: {allow_lan}\n"));
        fake.write_data("profiles/default.yaml", "mixed-port: 17899\n");
        let mac = Mac::new(&["Wi-Fi"]);
        let mut options = fake.options();
        options.runner = mac.clone();
        options.limits = Default::default();
        let noctur = noctur_core::Noctur::open(options).await.unwrap();
        let mut events = noctur.events();
        noctur.start_core().await.unwrap().await.unwrap().unwrap();
        let off = |e: &Event| {
            if let Event::SystemProxySwitchedOff(e) = e { Some(e.clone()) } else { None }
        };
        let start = next_event(&mut events, off).await;
        let connect = noctur.connect().await.unwrap_err();
        for error in [start, connect] {
            assert!(
                matches!(&error, Error::ProxyPortClosed { port: 17899, reason } if !reason.is_empty()),
                "allow-lan {allow_lan}: {error:?}"
            );
        }
        assert_eq!((mac.changes().len(), noctur.connected_since()), (0, None));
        drop(other);
        noctur.connect().await.unwrap();
        assert_eq!(mac.on().len(), 3);
        noctur.shut_down().await;
    }
}
