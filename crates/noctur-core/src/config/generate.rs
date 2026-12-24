//! Puts the config together: the profile, the user's rule changes, the settings over it, then the
//! clean-up.

use std::path::Path;

use super::ports::{self, PORT_KEYS, Port};
use super::{clean, rules, tun_dns};
use crate::address;
use crate::files::{is_core_config, is_download_place};
use crate::settings::app::{AppSettings, strings};
use crate::settings::core::CoreSettings;
use crate::yaml::{Map, Node};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Silent,
    Error,
    Warning,
    Info,
    Debug,
}

impl LogLevel {
    const ALL: [LogLevel; 5] =
        [LogLevel::Silent, LogLevel::Error, LogLevel::Warning, LogLevel::Info, LogLevel::Debug];

    pub fn name(self) -> &'static str {
        match self {
            LogLevel::Silent => "silent",
            LogLevel::Error => "error",
            LogLevel::Warning => "warning",
            LogLevel::Info => "info",
            LogLevel::Debug => "debug",
        }
    }

    fn read(map: &Map) -> Option<Self> {
        let name = map.str("log-level")?;
        Self::ALL.into_iter().find(|level| level.name() == name)
    }
}

/// What a config is made of.
pub struct Sources<'a> {
    pub profile: Map,
    /// The user's changes to the profile's rules.
    pub rule_changes: Option<Map>,
    pub core: &'a CoreSettings,
    pub app: &'a AppSettings,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Generated {
    pub config: Map,
    /// The level the user or the profile asks for. The core starts with at least "info", since Noctur
    /// reads its start from the log, and gets this level afterwards.
    pub log_level: LogLevel,
    pub ports: [Port; 5],
}

impl Generated {
    pub fn tun(&self) -> bool {
        self.config.map("tun").is_some_and(|tun| tun.truthy("enable"))
    }

    /// The level the core starts with.
    pub fn start_log_level(&self) -> LogLevel {
        LogLevel::read(&self.config).unwrap_or(LogLevel::Info)
    }

    /// The proxy port that is open now; None while disconnected.
    pub fn open_mixed_port(&self) -> Option<u16> {
        self.config.i64(ports::MIXED_PORT).and_then(|n| u16::try_from(n).ok()).filter(|n| *n > 0)
    }

    pub fn mixed_port(&self) -> u16 {
        self.ports.iter().find(|p| p.key == ports::MIXED_PORT).map_or(0, |p| p.value)
    }

    /// The names of the rule and proxy providers the core starts.
    pub fn providers(&self) -> Vec<String> {
        ["rule-providers", "proxy-providers"]
            .iter()
            .filter_map(|key| self.config.map(key))
            .flat_map(|map| map.keys().map(str::to_owned).collect::<Vec<_>>())
            .collect()
    }
}

/// Ways to reach the core's controller other than Noctur's own: the core is controlled through a socket
/// or pipe Noctur names when it starts it, and the user's `external-controller`. A subscription is not
/// trusted to open another one, nor a DNS server on the user's, which answers without the password. `tls` is
/// the certificate of the first of them, and holds certificate authorities the core would trust for its own
/// downloads, the web panel and the geo databases.
const OTHER_CONTROLLERS: [&str; 5] = [
    "external-controller-tls",
    "external-controller-unix",
    "external-controller-pipe",
    "external-doh-server",
    "tls",
];

/// What else opens a port besides the port keys: inbound listeners, port forwarding and the inbound
/// servers of older cores.
const OTHER_INBOUNDS: [&str; 5] = ["listeners", "tunnels", "ss-config", "vmess-config", "tuic-server"];

pub fn generate(sources: Sources) -> Generated {
    let Sources { mut profile, rule_changes, core, app } = sources;
    for key in OTHER_CONTROLLERS {
        profile.remove(key);
    }
    keep_the_system_out(&mut profile);
    keep_inbounds_local(&mut profile);
    let ports = ports::ports(&profile, core, app);
    let settings = settings_to_merge(&mut profile, core, app, &ports);
    profile_rules(&mut profile, rule_changes);

    let mut config = profile;
    config.merge(&settings);
    let log_level = LogLevel::read(&config).unwrap_or(LogLevel::Info);
    let tun = config.map("tun").is_some_and(|tun| tun.truthy("enable"));
    if !tun && !app.proxy_mode() {
        // Disconnected: the core runs, for delay tests and the proxy list, with every port closed.
        for key in PORT_KEYS {
            config.set(key, 0_i64);
        }
        for key in OTHER_INBOUNDS {
            config.remove(key);
        }
        if let Some(dns) = config.map_mut("dns") {
            dns.remove("listen");
        }
    } else if !config.truthy("allow-lan") {
        // The user's own settings can name an address too, which "Allow LAN Connection" opens.
        keep_inbounds_local(&mut config);
    }
    if !matches!(LogLevel::read(&config), Some(LogLevel::Info | LogLevel::Debug)) {
        config.set("log-level", "info");
    }
    clean::clean(&mut config, app);
    if cfg!(target_os = "macos") && app.tun_sets_dns() {
        tun_dns::apply(&mut config);
    }
    Generated { config, log_level, ports }
}

/// Takes out what lets a subscription change the computer itself, as the core has the rights for it: a TUN of
/// its own, which would take all traffic while Noctur shows its TUN off, a listener that serves the
/// computer's files as the web page it pretends to be (`masquerade`), setting the clock, and firewall rules of
/// its own (`iptables`, on Linux). The core ends itself when it cannot set those, which is the case with the TUN
/// on and with the ports closed while disconnected.
fn keep_the_system_out(profile: &mut Map) {
    profile.remove("iptables");
    if let Some(listeners) = profile.get_mut("listeners").and_then(Node::as_seq_mut) {
        let is_tun = |listener: &Node| {
            let kind = listener.as_map().and_then(|listener| listener.str("type"));
            kind.is_some_and(|kind| kind.trim().eq_ignore_ascii_case("tun"))
        };
        listeners.retain(|listener| !is_tun(listener));
        for listener in listeners.iter_mut().filter_map(Node::as_map_mut) {
            // The core reads the key in any letter case, and takes the old long s for an s.
            let keys = listener.keys().filter(|key| key.to_lowercase().replace('ſ', "s") == "masquerade");
            for key in keys.map(str::to_owned).collect::<Vec<_>>() {
                listener.remove(&key);
            }
        }
    }
    if let Some(ntp) = profile.map_mut("ntp") {
        ntp.remove("write-to-system");
    }
}

/// Takes the path away from a subscription's providers that would be saved over something else in the core's
/// work folder `work`: the core writes a download to its path, whatever is there, and reads its own files from
/// that folder again. Without a path it keeps the download in a folder of its own. The core reads the key in any
/// letter case. A provider of the type "file" is not downloaded and may lie anywhere but on the config.
pub fn keep_providers_apart(config: &mut Map, work: &Path) {
    for key in ["proxy-providers", "rule-providers"] {
        for (_, provider) in config.map_mut(key).into_iter().flat_map(Map::iter_mut) {
            let Some(provider) = provider.as_map_mut() else { continue };
            let is_file = provider.str("type") == Some("file");
            let is_refused = |(key, value): (&str, &Node)| {
                let path = Path::new(value.as_str().filter(|_| key.eq_ignore_ascii_case("path"))?);
                let fine = if is_file { !is_core_config(work, path) } else { is_download_place(work, path) };
                (!fine).then(|| key.to_owned())
            };
            let paths: Vec<String> = provider.iter().filter_map(is_refused).collect();
            for key in paths {
                provider.remove(&key);
            }
        }
    }
}

/// The address inbounds are bound to when they are not open to the network.
const LOCAL: &str = "127.0.0.1";

/// Binds the other inbounds to the computer itself, as "Allow LAN Connection" off does for the port keys:
/// mihomo applies `allow-lan` to those only. A profile's are never open to the network. They can do without the
/// password and the address ranges of Core Settings, which does not show them, so "Allow LAN Connection" speaks
/// for the ports it lists.
fn keep_inbounds_local(config: &mut Map) {
    for listener in config.get_mut("listeners").and_then(Node::as_seq_mut).into_iter().flatten() {
        if let Some(listener) = listener.as_map_mut()
            && !listener.str("listen").is_some_and(is_local_host)
        {
            listener.set("listen", LOCAL);
        }
    }
    for tunnel in config.get_mut("tunnels").and_then(Node::as_seq_mut).into_iter().flatten() {
        match tunnel {
            // network,address,target[,proxy]
            Node::Scalar(_) => {
                let Some(text) = tunnel.as_str() else { continue };
                let mut parts: Vec<String> = text.split(',').map(|part| part.trim().to_owned()).collect();
                if let Some(address) = parts.get_mut(1) {
                    *address = local_address(address);
                }
                *tunnel = Node::from(parts.join(","));
            }
            Node::Map(tunnel) => {
                if let Some(address) = tunnel.str("address").map(local_address) {
                    tunnel.set("address", address);
                }
            }
            Node::Seq(_) => {}
        }
    }
    for (parent, key) in [("dns", "listen"), ("tuic-server", "listen")] {
        if let Some(map) = config.map_mut(parent)
            && let Some(address) = map.str(key).map(local_address)
        {
            map.set(key, address);
        }
    }
    // Older inbound servers whose address sits inside a link.
    config.remove("ss-config");
    config.remove("vmess-config");
}

fn is_local_host(host: &str) -> bool {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Whether only this computer reaches what listens at `host:port`. Without a host that is every address.
pub fn is_local_address(address: &str) -> bool {
    address.rsplit_once(':').is_some_and(|(host, _)| is_local_host(host))
}

/// `host:port` with the host on the computer itself; the port stays.
fn local_address(address: &str) -> String {
    let address = address.trim();
    match address.rsplit_once(':') {
        Some(_) if is_local_address(address) => address.to_owned(),
        Some((_, port)) => format!("{LOCAL}:{port}"),
        None => address.to_owned(),
    }
}

/// The saved core settings without the parts the profile decides.
fn settings_to_merge(profile: &mut Map, core: &CoreSettings, app: &AppSettings, ports: &[Port; 5]) -> Map {
    let mut settings = core.0.clone();
    // IPv6 is the profile's choice.
    settings.remove("ipv6");
    // The proxy is open to the network only when the user says so: Core Settings shows it off while the
    // setting is not there.
    if profile.truthy("allow-lan") && !settings.contains("allow-lan") {
        settings.set("allow-lan", false);
    }
    if LogLevel::read(profile).is_some() {
        settings.remove("log-level");
    }
    for port in ports.iter().filter(|port| port.from_profile) {
        settings.remove(port.key);
    }
    if !app.control_dns() && profile.truthy("dns") {
        settings.remove("dns");
        settings.remove("hosts");
    }
    if !app.control_sniffer() && profile.truthy("sniffer") {
        settings.remove("sniffer");
    }
    if !app.control_tun()
        && let Some(tun) = profile.map_mut("tun")
    {
        // The profile's TUN settings, with Noctur's switch and the user's excluded addresses when
        // the profile has none.
        tun.set("enable", core.tun());
        let none = tun.get("route-exclude-address").is_none_or(|list| list.is_null() || list.is_empty());
        if none {
            match core.0.at(&["tun", "route-exclude-address"]) {
                Some(excluded) => tun.set("route-exclude-address", excluded.clone()),
                None => {
                    tun.remove("route-exclude-address");
                }
            }
        }
        settings.remove("tun");
    }
    settings
}

fn profile_rules(profile: &mut Map, changes: Option<Map>) {
    let mut own = profile.get("rules").and_then(strings).unwrap_or_default();
    if let Some(changes) = changes {
        own = rules::apply(own, &changes);
    }
    // The lookups of Home's address tiles go first.
    let mut all = address::rules(profile);
    all.append(&mut own);
    profile.set("rules", all);
}

/// The profile's first visible group, whose route Home shows.
pub fn main_group(profile: &Map) -> Option<&str> {
    profile
        .get("proxy-groups")
        .and_then(Node::as_seq)?
        .iter()
        .filter_map(Node::as_map)
        .find(|group| group.str("name").is_some_and(|name| name != "GLOBAL") && !group.truthy("hidden"))?
        .str("name")
}
