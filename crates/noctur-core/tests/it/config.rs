//! The config the core gets, compared with the one Noctur 1.5.5 generates from the same profile and
//! settings. `config-cases.json` holds its output. FAILS means: an update from 1.5 changes
//! how a connection works. NOCTUR_CONFIG_CASES names another file with more cases.

use noctur_core::config::{Generated, Sources, generate, keep_providers_apart};
use noctur_core::settings::app::AppSettings;
use noctur_core::settings::core::CoreSettings;
use noctur_core::yaml::parse_map;
use serde_json::{Value, json};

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
    generated_with(profile, connected, "")
}

/// The same with core settings the user has changed, with Noctur's own DNS settings when `core` holds some.
fn generated_with(profile: &str, connected: bool, core: &str) -> noctur_core::yaml::Map {
    let changed = parse_map(core).unwrap_or_default();
    let mut app = noctur_core::settings::defaults::app();
    app.set("proxyMode", connected);
    app.set("controlDns", changed.contains("dns"));
    let mut core = noctur_core::settings::defaults::core();
    core.merge(&changed);
    generate(Sources {
        profile: parse_map(profile).unwrap(),
        rule_changes: None,
        core: &CoreSettings(core),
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

// Guards against a subscription that takes all traffic through a TUN of its own while Noctur shows its TUN
// off, sets the computer's clock or firewall, which can end the core on Linux, or opens a DNS server on the user's
// controller that asks for no password.
#[test]
fn a_subscription_cannot_change_the_computer() {
    let profile = "listeners:\n  - {name: t, type: tun, auto-route: true}\n  - {name: s, type: socks, port: 7999}\n\
                   ntp: {enable: true, write-to-system: true, server: time.example}\n\
                   iptables: {enable: true}\nexternal-doh-server: /dns-query\nproxies: []\n";
    let config = generated_from(profile, true);
    let listeners = config.get("listeners").unwrap().to_json();
    assert_eq!(listeners.as_array().unwrap().len(), 1, "{listeners}");
    assert_eq!(listeners[0]["type"], "socks");
    assert!(!config.map("ntp").unwrap().contains("write-to-system"));
    assert!(!config.contains("external-doh-server") && !config.contains("iptables"));
}

// Guards against a long list of DNS servers freezing the app with the TUN on, when each server is compared with
// all before it. The time leaves room for a slow computer; comparing takes many times as long.
#[test]
fn a_long_list_of_dns_servers_takes_no_time() {
    let servers: String = (0..50_000).map(|i| format!(", server-{i}")).collect();
    let profile = format!("proxies: []\ndns: {{enable: true, nameserver: [system, system{servers}]}}\n");
    let sources = Sources {
        profile: parse_map(&profile).unwrap(),
        rule_changes: None,
        core: &CoreSettings(parse_map("tun: {enable: true}").unwrap()),
        app: &AppSettings(parse_map("proxyMode: true").unwrap()),
    };
    let start = std::time::Instant::now();
    let config = generate(sources).config;
    assert!(start.elapsed().as_secs() < 3, "{:?}", start.elapsed());
    // The stand-ins for `system` are there once.
    assert_eq!(config.at(&["dns", "nameserver"]).unwrap().as_seq().unwrap().len(), 50_002);
}

// Guards against a core that refuses every config after the user typed an address without "/32".
#[test]
fn addresses_reach_the_core_as_ranges() {
    let core = "allow-lan: true\nlan-allowed-ips: [192.168.1.5, 10.0.0.0/8]\nlan-disallowed-ips: ['fe80::1']\n\
                authentication: ['a:b']\nskip-auth-prefixes: [10.1.1.1]\n\
                tun: {enable: true, route-exclude-address: [1.2.3.4]}\n\
                sniffer: {enable: true, skip-dst-address: [5.6.7.8, 'geoip:cn']}\n";
    let app = "proxyMode: true\ncontrolTun: true\ncontrolSniff: true\n";
    let sources = Sources {
        profile: parse_map("proxies: []").unwrap(),
        rule_changes: None,
        core: &CoreSettings(parse_map(core).unwrap()),
        app: &AppSettings(parse_map(app).unwrap()),
    };
    let config = noctur_core::yaml::Node::Map(generate(sources).config).to_json();
    assert_eq!(config["lan-allowed-ips"], json!(["192.168.1.5/32", "10.0.0.0/8", "127.0.0.1/8"]));
    assert_eq!(config["lan-disallowed-ips"], json!(["fe80::1/128"]));
    assert_eq!(config["skip-auth-prefixes"], json!(["10.1.1.1/32"]));
    assert_eq!(config["tun"]["route-exclude-address"], json!(["1.2.3.4/32"]));
    assert_eq!(config["sniffer"]["skip-dst-address"], json!(["5.6.7.8/32", "geoip:cn"]));
}

// Guards against a rule that is in neither place after the user moved it, by deleting it and adding it
// again somewhere else.
#[test]
fn a_rule_can_be_moved() {
    let rules = ["DOMAIN,a.com,DIRECT", "DOMAIN,b.com,DIRECT", "DOMAIN,c.com,DIRECT", "MATCH,DIRECT"];
    let apply = |changes: &str| {
        noctur_core::config::rules::apply(rules.map(String::from).to_vec(), &parse_map(changes).unwrap())
    };
    let first = "prepend: ['DOMAIN,b.com,DIRECT']\ndelete: ['DOMAIN,b.com,DIRECT']";
    assert_eq!(apply(first), [rules[1], rules[0], rules[2], rules[3]]);
    // One place from the end, counted as the editor shows it.
    let last = "append: ['1,DOMAIN,a.com,DIRECT']\ndelete: ['DOMAIN,a.com,DIRECT']";
    assert_eq!(apply(last), [rules[1], rules[2], rules[0], rules[3]]);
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
// the network, past the password of Core Settings when "Allow LAN Connection" is on; and against that switch
// not opening the user's own ports.
#[test]
fn a_profiles_inbounds_stay_on_this_computer() {
    let profile = "listeners:\n  - {name: in, type: socks, port: 7999, listen: 0.0.0.0}\n  - {name: two, type: http, port: 7998}\n\
                   tunnels:\n  - 'tcp/udp, 0.0.0.0:6553, 8.8.8.8:53, DIRECT'\n  - {network: [tcp], address: ':7777', target: 'a.example:80'}\n\
                   dns: {enable: true, listen: 0.0.0.0:1053}\ntuic-server: {enable: true, listen: '[::]:10443'}\n\
                   ss-config: 'ss://AEAD_CHACHA20_POLY1305:password@:8388'\nproxies: []\n";
    for core in ["allow-lan: false", "allow-lan: true"] {
        let config = generated_with(profile, true, core);
        let yaml = config.to_yaml();
        assert_eq!(config.truthy("allow-lan"), core.ends_with("true"), "{yaml}");
        assert_eq!(config.i64("mixed-port"), Some(7897), "{yaml}");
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

    let listen = |core: &str| {
        let config = generated_with(profile, true, core);
        config.at(&["dns", "listen"]).and_then(|l| l.as_str()).map(str::to_owned)
    };
    assert_eq!(listen("allow-lan: true\ndns: {enable: true}").as_deref(), Some("127.0.0.1:1053"));
    assert_eq!(listen("allow-lan: true\ndns: {listen: '0.0.0.0:53'}").as_deref(), Some("0.0.0.0:53"));
    assert_eq!(listen("allow-lan: false\ndns: {listen: '0.0.0.0:53'}").as_deref(), Some("127.0.0.1:53"));
}

// Guards against a subscription that hides settings behind a line end only the core knows: Noctur saw one harmless
// text, and the core a controller without a password and a TUN of the subscription's own.
#[test]
fn a_subscription_cannot_hide_settings_from_noctur() {
    for end in ['\u{85}', '\u{2028}', '\u{2029}'] {
        let profile = format!("note: x{end}listeners:{end} [1]\n{end}secret: y\nproxies: []\n");
        let yaml = generated_from(&profile, true).to_yaml();
        assert!(yaml.contains("note") && !yaml.contains(end), "{yaml}");
    }
    let hidden = parse_map("note: x\u{2028}external-controller:\u{2028} 0.0.0.0:9090\n").unwrap();
    assert_eq!(hidden.to_yaml(), "note: \"x\\u2028external-controller:\\u2028 0.0.0.0:9090\"\n");
}

// Guards against a subscription that has the core trust its own certificate authority, for a forged web panel, or
// opens a listener that hands out the computer's files.
#[test]
fn a_subscription_cannot_forge_the_panel_or_serve_files() {
    let profile = "tls: {custom-certifactes: [x]}\nlisteners:\n\
                   \x20 - {name: h, type: hysteria2, port: 7999, Masquerade: 'file:///', masquerade: 'file:///', ma\u{17f}querade: 'file:///'}\nproxies: []\n";
    let config = generated_from(profile, true);
    let yaml = config.to_yaml();
    assert!(!config.contains("tls") && !yaml.to_lowercase().contains("querade"), "{yaml}");
    assert!(yaml.contains("hysteria2"), "{yaml}");
}

// Guards against a subscription's provider downloading over the config Noctur writes for the core, which
// the core then loads unchecked on its next reload, over the web panel's page, which gets the controller's
// password, or over the geo databases every profile uses.
#[test]
fn a_provider_cannot_download_over_the_cores_files() {
    let work = std::path::Path::new("/data/work");
    let profile = "rule-providers:\n  a: {type: http, url: 'https://a.example/x', path: ./config.yaml}\n\
                   \x20 b: {type: http, url: 'https://a.example/y', path: rules/../CONFIG.yaml}\n\
                   \x20 c: {type: http, url: 'https://a.example/z', path: /data/work/config.yaml}\n\
                   \x20 d: {type: http, url: 'https://a.example/w', path: ./rules/d.yaml}\n\
                   \x20 g: {type: http, url: 'https://a.example/g', path: ./ui/index.html}\n\
                   \x20 h: {type: http, url: 'https://a.example/h', path: rules/../UI/x/index.html}\n\
                   \x20 i: {type: http, url: 'https://a.example/i', path: ./geosite.dat}\n\
                   \x20 j: {type: http, url: 'https://a.example/j', path: ./con\u{fb01}g.yaml}\n\
                   \x20 k: {type: http, url: 'https://a.example/k', path: /elsewhere/k.yaml}\n\
                   \x20 l: {type: file, path: ./l.yaml}\n\
                   \x20 m: {type: file, path: ./config.yaml}\n\
                   \x20 f: {Type: http, Url: 'https://a.example/u', Path: ./config.yaml}\n\
                   proxy-providers:\n  e: {type: http, url: 'https://a.example/v', path: config.yaml}\nproxies: []\n";
    let mut config = generated_from(profile, true);
    keep_providers_apart(&mut config, work);
    let path =
        |kind: &str, name: &str| config.at(&[kind, name, "path"]).and_then(|p| p.as_str()).map(str::to_owned);
    for name in ["a", "b", "c", "g", "h", "i", "j", "m"] {
        assert_eq!(path("rule-providers", name), None, "{}", config.to_yaml());
    }
    assert_eq!(path("proxy-providers", "e"), None, "{}", config.to_yaml());
    // The core reads its keys in any letter case.
    assert!(config.at(&["rule-providers", "f", "Path"]).is_none(), "{}", config.to_yaml());
    // In a folder of its own, in one the core itself decides about, and a file the user put there.
    for (name, kept) in [("d", "./rules/d.yaml"), ("k", "/elsewhere/k.yaml"), ("l", "./l.yaml")] {
        assert_eq!(path("rule-providers", name).as_deref(), Some(kept));
    }
}
