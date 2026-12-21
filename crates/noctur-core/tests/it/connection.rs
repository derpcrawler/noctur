//! Connecting, the system proxy, wake and the network, with a Mac's settings in memory.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use noctur_core::settings::app::Method;
use noctur_core::yaml::parse_map;
use noctur_core::{Error, Event, Noctur};
use serde_json::json;

use super::fake::{Fake, eventually, next_event, seen};
use super::mac::{Mac, Setting};

const SYSTEM_PROXY: &str =
    "sysProxy: {enable: true, mode: manual}\nmainSwitchMode: sysproxy\nproxyMode: false\n";
const CONNECTED: &str = "sysProxy: {enable: true, mode: manual}\nmainSwitchMode: sysproxy\nproxyMode: true\n";
const COMPANY: &str = "Ethernet webproxy proxy.example.com:8080";

async fn open_on(fake: &Fake, mac: &Arc<Mac>) -> Arc<Noctur> {
    let mut options = fake.options();
    options.runner = mac.clone();
    let source = mac.clone();
    options.interfaces = Arc::new(move || source.interfaces());
    let noctur = Noctur::open(options).await.unwrap();
    // The check for settings an earlier run left on is done.
    eventually("the first look at the system proxy", || noctur.system_proxy_idle()).await;
    noctur
}

async fn running_on(fake: &Fake, mac: &Arc<Mac>) -> Arc<Noctur> {
    let noctur = open_on(fake, mac).await;
    noctur.start_core().await.unwrap().await.unwrap().unwrap();
    noctur
}

fn all_at(service: &str, port: u16) -> Vec<String> {
    ["securewebproxy", "socksfirewallproxy", "webproxy"]
        .map(|kind| format!("{service} {kind} 127.0.0.1:{port}"))
        .to_vec()
}

// Guards against a proxy that is lost when the Mac changes from Wi-Fi to Ethernet, a system that points at
// a port that is not open yet, and settings left behind after a Disconnect.
#[tokio::test]
async fn system_proxy_covers_every_service() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Ethernet", "Wi-Fi"]));
    fake.write_data("config.yaml", SYSTEM_PROXY);
    fake.write_data("profiles/default.yaml", "mixed-port: 7890\n");
    let noctur = running_on(&fake, &mac).await;
    fake.answers(json!({"PUT /configs": {"delay_ms": 100}}));
    let connecting = tokio::spawn({
        let noctur = noctur.clone();
        async move { noctur.connect().await }
    });
    eventually("the reload", || fake.reloads() == 1).await;
    assert!(mac.changes().is_empty(), "the system points at a port that is not open yet");
    connecting.await.unwrap().unwrap();
    assert_eq!(mac.on(), [all_at("Ethernet", 7890), all_at("Wi-Fi", 7890)].concat());
    assert!(noctur.app_settings().proxy_mode() && noctur.connected_since().is_some());

    noctur.disconnect().await.unwrap();
    assert_eq!(mac.on(), [""; 0]);
    assert!(!noctur.app_settings().proxy_mode() && noctur.connected_since().is_none());
}

// Guards against switching off a company's proxy (1.5 did at every start), and against leaving on what a
// killed Noctur had set, also when the port in the settings is another one by now.
#[tokio::test]
async fn only_our_own_proxy_is_taken_back() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Ethernet", "Wi-Fi"]));
    let company = Setting(true, "proxy.example.com".into(), "8080".into());
    mac.set("Ethernet", "webproxy", company.clone());
    mac.set("Wi-Fi", "webproxy", Setting(true, "127.0.0.1".into(), "7897".into()));
    mac.set("Wi-Fi", "socksfirewallproxy", Setting(true, "127.0.0.1".into(), "1080".into()));
    let noctur = open_on(&fake, &mac).await;
    let other_app = "Wi-Fi socksfirewallproxy 127.0.0.1:1080";
    assert_eq!(mac.on(), [COMPANY, other_app]);
    drop(noctur);

    fake.write_data("config.yaml", CONNECTED);
    let noctur = running_on(&fake, &mac).await;
    assert_eq!(mac.on().len(), 6);
    drop(noctur); // killed: nothing is switched off
    mac.set("Ethernet", "webproxy", company);
    fake.write_data("config.yaml", SYSTEM_PROXY);
    fake.write_data("mihomo.yaml", "mixed-port: 7000\n");
    let _noctur = open_on(&fake, &mac).await;
    assert_eq!(mac.on(), [COMPANY]);
}

// Guards against no internet when Noctur opens connected but its core cannot start: the system proxy then
// pointed at a port that never opened.
#[tokio::test]
async fn a_start_that_fails_leaves_the_system_proxy_off() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
    fake.write_data("config.yaml", CONNECTED);
    fake.script(json!({"check_code": 1, "check_output": "level=error msg=\"proxy 0: missing type\"\n"}));
    let noctur = open_on(&fake, &mac).await;
    assert!(noctur.start_core().await.is_err());
    eventually("the system proxy settles", || noctur.system_proxy_idle()).await;
    assert_eq!(mac.on(), [""; 0]);
}

// Guards against no internet after a subscription moves the port, or after the user does.
#[tokio::test]
async fn the_system_proxy_follows_the_port() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
    fake.write_data("config.yaml", CONNECTED);
    fake.write_data("profiles/default.yaml", "mixed-port: 7890\n");
    let noctur = running_on(&fake, &mac).await;
    assert_eq!(mac.on(), all_at("Wi-Fi", 7890));
    noctur.set_profile_text("default", "mixed-port: 7891\n").await.unwrap();
    eventually("the profile's new port", || mac.on() == all_at("Wi-Fi", 7891)).await;
    noctur.change_app_settings(&parse_map("customPorts: [mixed-port]").unwrap()).unwrap();
    noctur.change_core_settings(&parse_map("mixed-port: 7001").unwrap()).await.unwrap();
    eventually("the user's port", || mac.on() == all_at("Wi-Fi", 7001)).await;
}

// Guards against a port that opens while disconnected when the user changes it.
#[tokio::test]
async fn a_port_change_while_disconnected_opens_no_port() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
    fake.write_data("config.yaml", SYSTEM_PROXY);
    let noctur = running_on(&fake, &mac).await;
    noctur.change_app_settings(&parse_map("customPorts: [mixed-port]").unwrap()).unwrap();
    noctur.change_core_settings(&parse_map("mixed-port: 7001").unwrap()).await.unwrap();
    let sent: Vec<_> = fake
        .events()
        .into_iter()
        .filter(|e| e["event"] == "request" && e["method"] == "PATCH" && e["target"] == "/configs")
        .map(|e| e["body"]["mixed-port"].clone())
        .collect();
    assert_eq!(sent, [serde_json::json!(0)]);
}

// Guards against a system left pointing at a closed port by a quit: behind a slow change that is still
// running, while offline, and with a Connect that comes too late.
#[tokio::test]
async fn a_quit_takes_the_proxy_back() {
    for offline in [false, true] {
        let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
        fake.write_data("config.yaml", SYSTEM_PROXY);
        let noctur = running_on(&fake, &mac).await;
        if offline {
            noctur.connect().await.unwrap();
            mac.go_offline(true);
        } else {
            mac.pause_ms.store(20, Ordering::SeqCst);
            let noctur = noctur.clone();
            tokio::spawn(async move { noctur.connect().await });
            eventually("the first change", || !mac.changes().is_empty()).await;
        }
        noctur.shut_down().await;
        assert_eq!(mac.on(), [""; 0], "offline: {offline}");
        let _ = noctur.connect().await;
        assert_eq!(mac.on(), [""; 0], "offline: {offline}");
    }
}

// Guards against a Mac without a network getting a proxy at once, and against a late retry switching it
// on after the user disconnected.
#[tokio::test]
async fn switching_on_waits_for_a_network() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
    fake.write_data("config.yaml", SYSTEM_PROXY);
    let noctur = running_on(&fake, &mac).await;
    mac.go_offline(true);
    noctur.connect().await.unwrap();
    assert_eq!(mac.on(), [""; 0]);
    mac.go_offline(false);
    eventually("the retry", || mac.on() == all_at("Wi-Fi", 7897)).await;

    noctur.disconnect().await.unwrap();
    mac.go_offline(true);
    noctur.connect().await.unwrap();
    noctur.disconnect().await.unwrap();
    mac.go_offline(false);
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(mac.on(), [""; 0]);
}

// Guards against a PAC mode whose script the system cannot load, that names the wrong port, or that keeps
// the old port after it moved.
#[tokio::test]
async fn a_pac_script_is_served_while_connected() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
    fake.write_data(
        "config.yaml",
        "sysProxy: {enable: true, mode: auto}\nmainSwitchMode: sysproxy\nproxyMode: false\n",
    );
    let noctur = running_on(&fake, &mac).await;
    noctur.connect().await.unwrap();
    let on = mac.on();
    let url = on[0].strip_prefix("Wi-Fi autoproxy ").unwrap().trim_end_matches(':').to_owned();
    assert_eq!(on.len(), 1);
    let script = reqwest::get(&url).await.unwrap().text().await.unwrap();
    assert!(script.contains("PROXY 127.0.0.1:7897;"), "{script}");

    // A new port reaches the script. It is served anew by a task in the background, so the test waits
    // for the script to name the port, as long as `eventually` waits for anything: the time that takes
    // depends on how busy the machine is.
    noctur.change_core_settings(&parse_map("mixed-port: 7999").unwrap()).await.unwrap();
    let start = std::time::Instant::now();
    let mut script = String::new();
    while !script.contains("PROXY 127.0.0.1:7999;") {
        assert!(start.elapsed() < Duration::from_secs(10), "the script keeps the old port: {script}");
        tokio::time::sleep(Duration::from_millis(5)).await;
        let url = mac.on()[0].strip_prefix("Wi-Fi autoproxy ").unwrap().trim_end_matches(':').to_owned();
        if let Ok(answer) = reqwest::get(&url).await {
            script = answer.text().await.unwrap_or_default();
        }
    }
    noctur.disconnect().await.unwrap();
    assert_eq!(mac.on(), [""; 0]);
    eventually("the server is gone", || {
        std::net::TcpStream::connect(url.trim_start_matches("http://").trim_end_matches("/pac")).is_err()
    })
    .await;
}

// Guards against PAC mode showing Connected with the proxy's port closed: the script then names port 0,
// and every address goes direct.
#[tokio::test]
async fn pac_mode_needs_the_port_its_script_names() {
    for (script, refused) in [("", true), ("pacScript: 'return \"PROXY 10.0.0.2:3128\";'", false)] {
        let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
        let settings = format!(
            "sysProxy: {{enable: true, mode: auto, {script}}}\nmainSwitchMode: sysproxy\nproxyMode: false\n"
        );
        fake.write_data("config.yaml", &settings);
        let noctur = running_on(&fake, &mac).await;
        noctur.change_core_settings(&parse_map("mixed-port: 0").unwrap()).await.unwrap();
        let switched = noctur.switch(Method::SysProxy, true).await;
        assert_eq!(switched == Err(Error::NoProxyPort), refused, "{script}: {switched:?}");
    }
}

// Guards against Connect showing a connection that is not there: with no port to point at, with a config
// the core refuses, and with a core that was down.
#[tokio::test]
async fn a_connect_that_fails_leaves_the_connection_off() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
    let noctur = running_on(&fake, &mac).await;
    noctur.change_core_settings(&parse_map("mixed-port: 0").unwrap()).await.unwrap();
    assert_eq!(noctur.switch(Method::SysProxy, true).await, Err(Error::NoProxyPort));
    assert_eq!(noctur.change_method(Method::SysProxy).await, Ok(()), "only the choice for later");
    assert_eq!(noctur.change_method(Method::Tun).await, Ok(()));

    fake.answers(json!({"PUT /configs": {"status": 400, "body": {"message": "no"}}}));
    assert_eq!(noctur.connect().await, Err(Error::ProfileRejected("no".into())));
    assert!(!noctur.core_settings().tun());
    assert_eq!(noctur.connected_since(), None);

    fake.answers(json!({}));
    noctur.stop_core().await;
    noctur.connect().await.unwrap();
    assert!(noctur.core_is_running() && noctur.core_settings().tun());
}

// Guards against a moment without any connection becoming a permanent one: the old method comes back when
// the new one does not work, and one that cannot work is refused before the old one stops.
#[tokio::test]
async fn a_change_of_method_keeps_the_user_connected() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
    fake.write_data("config.yaml", CONNECTED);
    let noctur = running_on(&fake, &mac).await;
    let mut events = noctur.events();
    let since = noctur.connected_since();
    fake.answers(json!({"GET /configs": {"body": {"tun": {"enable": false}}}}));
    noctur.change_method(Method::Tun).await.unwrap();
    let app = noctur.app_settings();
    assert!(app.proxy_mode() && app.method() == Method::SysProxy && !noctur.core_settings().tun());
    assert_eq!(mac.on(), all_at("Wi-Fi", 7897));
    assert!(seen(&mut events).iter().any(|e| matches!(e, Event::TunSwitchedOff(_))));

    fake.answers(json!({}));
    let reloads = fake.reloads();
    let since_now = noctur.connected_since();
    noctur.change_method(Method::Tun).await.unwrap();
    assert!(noctur.core_settings().tun() && !noctur.app_settings().proxy_mode());
    assert_eq!(fake.reloads(), reloads + 1);
    assert_eq!((mac.on().len(), since.is_some()), (0, true));
    assert_eq!(noctur.connected_since(), since_now, "the connected time goes on");

    noctur.change_core_settings(&parse_map("mixed-port: 0").unwrap()).await.unwrap();
    let reloads = fake.reloads();
    assert_eq!(noctur.change_method(Method::SysProxy).await, Err(Error::NoProxyPort));
    assert!(noctur.core_settings().tun());
    assert_eq!(fake.reloads(), reloads, "the running method was interrupted");
}

// Guards against a Disconnect that a change of method under way undoes.
#[tokio::test]
async fn a_disconnect_during_a_change_of_method_wins() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
    fake.write_data("config.yaml", "sysProxy: {enable: true}\nproxyMode: false\n");
    fake.write_data("mihomo.yaml", "tun: {enable: true}\n");
    let noctur = running_on(&fake, &mac).await;
    // The first step, switching the TUN off, takes its time.
    fake.answers(json!({"PATCH /configs": {"delay_ms": 150}}));
    let change = tokio::spawn({
        let noctur = noctur.clone();
        async move { noctur.change_method(Method::SysProxy).await }
    });
    eventually("the first step", || fake.requests().iter().any(|r| r == "PATCH /configs")).await;
    noctur.disconnect().await.unwrap();
    change.await.unwrap().unwrap();
    assert!(!noctur.core_settings().tun() && !noctur.app_settings().proxy_mode());
    assert_eq!(noctur.app_settings().method(), Method::SysProxy);
    assert_eq!((mac.changes().len(), noctur.connected_since()), (0, None));
}

// Guards against no internet after sleep: dead connections in the core, a system proxy macOS dropped, and
// a core that does not answer any more.
#[tokio::test]
async fn a_wake_brings_the_connection_back() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
    fake.write_data("config.yaml", CONNECTED);
    let noctur = running_on(&fake, &mac).await;
    mac.set("Wi-Fi", "webproxy", Setting::default());
    let reloads = fake.reloads();
    noctur.woke_up().await;
    assert_eq!(fake.reloads(), reloads + 1);
    assert_eq!(mac.on(), all_at("Wi-Fi", 7897));

    fake.answers(json!({"GET /version": {"status": 500, "body": {}}}));
    let waking = tokio::spawn({
        let noctur = noctur.clone();
        async move { noctur.woke_up().await }
    });
    eventually("the new core", || fake.started().len() == 2).await;
    fake.answers(json!({}));
    waking.await.unwrap();
    assert_eq!(fake.alive(), 1);
}

// Guards against a wake that switches the system proxy on after the user disconnected, or starts a core
// that was stopped on purpose or by a quit.
#[tokio::test]
async fn a_wake_gives_way_to_the_user() {
    let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
    fake.write_data("config.yaml", CONNECTED);
    let noctur = running_on(&fake, &mac).await;
    let wake = || {
        let noctur = noctur.clone();
        tokio::spawn(async move { noctur.woke_up().await })
    };
    let asked = fake.requests().len();
    fake.answers(json!({"GET /version": {"delay_ms": 150}}));
    let waking = wake();
    eventually("the question to the core", || fake.requests().len() > asked).await;
    noctur.disconnect().await.unwrap();
    waking.await.unwrap();
    assert_eq!(mac.on(), [""; 0]);

    noctur.stop_core().await;
    wake().await.unwrap();
    assert!(!noctur.core_is_running(), "a core stopped on purpose came back");

    noctur.start_core().await.unwrap();
    let waking = wake();
    noctur.shut_down().await;
    waking.await.unwrap();
    assert_eq!((fake.started().len(), fake.alive()), (2, 0));
}

// Guards against a core that stays stopped when the network is back, and against one that is stopped for a
// user who did not ask for that.
#[tokio::test]
async fn the_core_follows_the_network_when_asked_to() {
    for wanted in [true, false] {
        let (fake, mac) = (Fake::new(), Mac::new(&["Wi-Fi"]));
        fake.write_data("config.yaml", &format!("{CONNECTED}networkDetection: {wanted}\n"));
        let noctur = running_on(&fake, &mac).await;
        mac.go_offline(true);
        if !wanted {
            tokio::time::sleep(Duration::from_millis(150)).await;
            assert!(noctur.core_is_running());
            continue;
        }
        eventually("the core stops", || !noctur.core_is_running() && mac.on().is_empty()).await;
        let mut events = noctur.events();
        mac.go_offline(false);
        next_event(&mut events, |e| matches!(e, Event::CoreStarted(2)).then_some(())).await;
        eventually("the system proxy", || mac.on() == all_at("Wi-Fi", 7897)).await;
    }
}
