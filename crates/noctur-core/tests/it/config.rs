//! The config the core gets, compared with the one Noctur 1.5.5 generates from the same profile and
//! settings. `config-cases.json` holds its output. FAILS means: an update from 1.5 changes
//! how a connection works. NOCTUR_CONFIG_CASES names another file with more cases.

use noctur_core::config::{Generated, Sources, generate, keep_providers_off_the_config};
use noctur_core::settings::app::AppSettings;
use noctur_core::settings::core::CoreSettings;
use noctur_core::yaml::parse_map;
use serde_json::Value;

fn cases(file: Option<String>) -> Vec<Value> {
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/it/config-cases.json");
    let text = std::fs::read_to_string(file.unwrap_or_else(|| own.into())).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn generate_case(case: &Value) -> Generated {
    let map = |key: &str| parse_map(case[key].as_str().unwrap_or_default()).unwrap();
    generate(Sources {
        profile: map("profile"),
        rule_changes: case["rules"].is_string().then(|| map("rules")),
        core: &CoreSettings(map("core")),
        app: &AppSettings(map("app")),
    })
}

/// The name of each case with the text the core gets.
pub fn generated_cases() -> Vec<(String, String)> {
    let text = |case: &Value| (case["name"].to_string(), generate_case(case).config.to_yaml());
    cases(None).iter().map(text).collect()
}

#[test]
fn configs_mean_the_same_as_those_of_1_5() {
    let cases = cases(std::env::var("NOCTUR_CONFIG_CASES").ok());
    assert!(cases.len() > 5);
    let mut wrong = 0;
    for case in &cases {
        let generated = generate_case(case);
        // Read back from the text the core gets.
        let ours = noctur_core::yaml::Node::Map(parse_map(&generated.config.to_yaml()).unwrap()).to_json();
        let level = generated.log_level.name();
        if ours != case["expected"] || level != case["logLevel"] {
            wrong += 1;
            if wrong <= 5 {
                eprintln!("{}: log level {level}, expected {}", case["name"], case["logLevel"]);
                print_difference("", &ours, &case["expected"]);
            }
        }
    }
    assert_eq!(wrong, 0, "of {} cases", cases.len());
}

fn print_difference(path: &str, ours: &Value, theirs: &Value) {
    match (ours, theirs) {
        (Value::Object(a), Value::Object(b)) => {
            let keys: std::collections::BTreeSet<_> = a.keys().chain(b.keys()).collect();
            for key in keys {
                let side = |map: &serde_json::Map<String, Value>| map.get(key).cloned();
                match (side(a), side(b)) {
                    (Some(a), Some(b)) => print_difference(&format!("{path}/{key}"), &a, &b),
                    (a, b) => eprintln!("  {path}/{key}: ours {a:?}, 1.5 {b:?}"),
                }
            }
        }
        _ if ours != theirs => eprintln!("  {path}: ours {ours}, 1.5 {theirs}"),
        _ => {}
    }
}

/// The config of `profile` with a new install's settings; `connected` in proxy mode.
fn generated_from(profile: &str, connected: bool) -> noctur_core::yaml::Map {
    let mut app = noctur_core::settings::defaults::app();
    app.set("proxyMode", connected);
    generate(Sources {
        profile: parse_map(profile).unwrap(),
        rule_changes: None,
        core: &CoreSettings(noctur_core::settings::defaults::core()),
        app: &AppSettings(app),
    })
    .config
}

// Guards against a subscription opening the proxy to every device on the network, with no password,
// while Core Settings shows "Allow LAN Connection" off.
#[test]
fn a_subscription_cannot_open_the_proxy_to_the_network() {
    let config = generated_from("allow-lan: true\nproxies: []\n", true);
    assert!(!config.truthy("allow-lan"), "{}", config.to_yaml());
}

// Guards against a subscription opening a second controller of the core, reachable from the network with
// a certificate and secret it chose.
#[test]
fn a_subscription_cannot_open_a_controller() {
    let profile =
        "external-controller-tls: 0.0.0.0:9443\nexternal-controller-unix: /tmp/c.sock\nproxies: []\n";
    let config = generated_from(profile, true);
    for key in ["external-controller-tls", "external-controller-unix", "external-controller-pipe"] {
        assert!(!config.contains(key), "{key} in {}", config.to_yaml());
    }
}

// Guards against ports a subscription opens staying open while Noctur shows Disconnected.
#[test]
fn disconnected_means_no_port_is_open() {
    let profile = "listeners:\n  - {name: in, type: socks, port: 7999, listen: 0.0.0.0}\n\
                   tunnels: ['tcp,0.0.0.0:6553,8.8.8.8:53,DIRECT']\n\
                   dns: {enable: true, listen: 0.0.0.0:1053}\nproxies: []\n";
    let config = generated_from(profile, false);
    assert!(!config.contains("listeners") && !config.contains("tunnels"), "{}", config.to_yaml());
    assert!(config.map("dns").is_none_or(|dns| !dns.contains("listen")), "{}", config.to_yaml());
}

// Guards against a subscription opening extra inbounds, a port forward or a DNS server to every device on
// the network while connected with "Allow LAN Connection" off.
#[test]
fn connected_inbounds_stay_on_this_computer() {
    let profile = "listeners:\n  - {name: in, type: socks, port: 7999, listen: 0.0.0.0}\n  - {name: two, type: http, port: 7998}\n\
                   tunnels:\n  - 'tcp/udp, 0.0.0.0:6553, 8.8.8.8:53, DIRECT'\n  - {network: [tcp], address: ':7777', target: 'a.example:80'}\n\
                   dns: {enable: true, listen: 0.0.0.0:1053}\ntuic-server: {enable: true, listen: '[::]:10443'}\n\
                   ss-config: 'ss://AEAD_CHACHA20_POLY1305:password@:8388'\nproxies: []\n";
    let config = generated_from(profile, true);
    let yaml = config.to_yaml();
    for listener in config.get("listeners").and_then(|l| l.as_seq()).unwrap() {
        assert_eq!(listener.as_map().unwrap().str("listen"), Some("127.0.0.1"), "{yaml}");
    }
    let tunnels = config.get("tunnels").and_then(|t| t.as_seq()).unwrap();
    assert_eq!(tunnels[0].as_str(), Some("tcp/udp,127.0.0.1:6553,8.8.8.8:53,DIRECT"), "{yaml}");
    assert_eq!(tunnels[1].as_map().unwrap().str("address"), Some("127.0.0.1:7777"), "{yaml}");
    assert_eq!(config.at(&["dns", "listen"]).and_then(|l| l.as_str()), Some("127.0.0.1:1053"), "{yaml}");
    assert_eq!(
        config.at(&["tuic-server", "listen"]).and_then(|l| l.as_str()),
        Some("127.0.0.1:10443"),
        "{yaml}"
    );
    assert!(!config.contains("ss-config"), "{yaml}");
}

// Guards against a subscription's provider downloading over the config Noctur writes for the core, which
// the core then loads unchecked on its next reload.
#[test]
fn a_provider_cannot_download_over_the_cores_config() {
    let work = std::path::Path::new("/data/work");
    let profile = "rule-providers:\n  a: {type: http, url: 'https://a.example/x', path: ./config.yaml}\n\
                   \x20 b: {type: http, url: 'https://a.example/y', path: rules/../CONFIG.yaml}\n\
                   \x20 c: {type: http, url: 'https://a.example/z', path: /data/work/config.yaml}\n\
                   \x20 d: {type: http, url: 'https://a.example/w', path: ./rules/d.yaml}\n\
                   proxy-providers:\n  e: {type: http, url: 'https://a.example/v', path: config.yaml}\nproxies: []\n";
    let mut config = generated_from(profile, true);
    keep_providers_off_the_config(&mut config, work);
    let path =
        |kind: &str, name: &str| config.at(&[kind, name, "path"]).and_then(|p| p.as_str()).map(str::to_owned);
    for name in ["a", "b", "c"] {
        assert_eq!(path("rule-providers", name), None, "{}", config.to_yaml());
    }
    assert_eq!(path("proxy-providers", "e"), None, "{}", config.to_yaml());
    assert_eq!(path("rule-providers", "d").as_deref(), Some("./rules/d.yaml"));
}
