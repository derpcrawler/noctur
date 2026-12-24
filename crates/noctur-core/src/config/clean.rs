//! Takes out of a config what only says "not set". Settings hold a value for every key, and some of these
//! values (port 0, an empty list, an empty string) are refused by the core or mean something else there.

use super::ports::PORT_KEYS;
use crate::settings::app::AppSettings;
use crate::yaml::{Map, Node};

/// An address or a range as the core takes it: "192.168.1.5" becomes "192.168.1.5/32", as the core refuses
/// an address by itself. None for anything else.
pub fn address_range(text: &str) -> Option<String> {
    let text = text.trim();
    let (address, bits) = text.split_once('/').map_or((text, None), |(address, bits)| (address, Some(bits)));
    let address: std::net::IpAddr = address.parse().ok()?;
    let most = if address.is_ipv4() { 32 } else { 128 };
    let bits = match bits {
        Some(bits) => bits.parse::<u8>().ok().filter(|bits| *bits <= most)?,
        None => most,
    };
    Some(format!("{address}/{bits}"))
}

/// Writes the addresses in a list as ranges. What is neither stays, for the core to name.
fn ranges(map: &mut Map, key: &str) {
    for item in map.get_mut(key).and_then(Node::as_seq_mut).into_iter().flatten() {
        if let Some(range) = item.as_str().and_then(address_range) {
            *item = range.into();
        }
    }
}

pub fn clean(config: &mut Map, app: &AppSettings) {
    for key in ["lan-allowed-ips", "lan-disallowed-ips", "skip-auth-prefixes"] {
        ranges(config, key);
    }
    if let Some(tun) = config.map_mut("tun") {
        ranges(tun, "route-exclude-address");
    }
    if let Some(sniffer) = config.map_mut("sniffer") {
        ranges(sniffer, "skip-dst-address");
        ranges(sniffer, "skip-src-address");
    }
    lan(config);
    switches(config);
    for key in PORT_KEYS.into_iter().chain(["keep-alive-idle", "keep-alive-interval"]) {
        if config.i64(key) == Some(0) {
            config.remove(key);
        }
    }
    texts(config);
    if is_empty_list(config, "authentication") {
        config.remove("authentication");
        config.remove("skip-auth-prefixes");
    }
    if app.control_tun() {
        tun(config);
    }
    if app.control_dns() {
        dns(config);
    }
    super::ipv6::add_fake_range(config);
    if app.control_sniffer() && !enabled(config, "sniffer") {
        config.remove("sniffer");
    }
    for key in ["proxies", "proxy-groups", "rules"] {
        if is_empty_list(config, key) {
            config.remove(key);
        }
    }
    for key in ["proxy-providers", "rule-providers"] {
        let nothing = |node: &Node| node.is_null() || node.as_map().is_some_and(Map::is_empty);
        if config.get(key).is_some_and(nothing) {
            config.remove(key);
        }
    }
}

fn is_empty_list(map: &Map, key: &str) -> bool {
    map.get(key).and_then(Node::as_seq).is_some_and(Vec::is_empty)
}

fn is_empty_text(map: &Map, key: &str) -> bool {
    map.str(key) == Some("")
}

fn enabled(config: &Map, section: &str) -> bool {
    config.map(section).is_some_and(|map| map.truthy("enable"))
}

/// Removes keys whose value is false, 0, empty or null.
fn remove_unset(map: &mut Map, keys: &[&str]) {
    for key in keys {
        if !map.truthy(key) {
            map.remove(key);
        }
    }
}

fn lan(config: &mut Map) {
    if !config.truthy("allow-lan") {
        config.remove("lan-allowed-ips");
        config.remove("lan-disallowed-ips");
        return;
    }
    if is_empty_list(config, "lan-allowed-ips") {
        config.remove("lan-allowed-ips");
    } else if let Some(allowed) = config.get_mut("lan-allowed-ips").and_then(Node::as_seq_mut) {
        // This computer keeps access to its own proxy.
        if !allowed.iter().any(|ip| ip.as_str().is_some_and(|ip| ip.starts_with("127.0.0.1/"))) {
            allowed.push("127.0.0.1/8".into());
        }
    }
    if is_empty_list(config, "lan-disallowed-ips") {
        config.remove("lan-disallowed-ips");
    }
}

fn switches(config: &mut Map) {
    // On is the core's default.
    if config.truthy("ipv6") {
        config.remove("ipv6");
    }
    remove_unset(
        config,
        &["unified-delay", "tcp-concurrent", "geodata-mode", "geo-auto-update", "disable-keep-alive"],
    );
    if let Some(profile) = config.map_mut("profile") {
        let keys = ["store-selected", "store-fake-ip"];
        if keys.iter().any(|key| profile.truthy(key)) {
            remove_unset(profile, &keys);
        } else {
            config.remove("profile");
        }
    }
}

fn texts(config: &mut Map) {
    if config.str("mode") == Some("rule") {
        config.remove("mode");
    }
    for key in ["interface-name", "secret", "global-client-fingerprint"] {
        if is_empty_text(config, key) {
            config.remove(key);
        }
    }
    if is_empty_text(config, "external-controller") {
        for key in ["external-controller", "external-ui", "external-ui-url", "external-controller-cors"] {
            config.remove(key);
        }
    } else if is_empty_text(config, "external-ui") {
        config.remove("external-ui");
        config.remove("external-ui-url");
    }
}

fn tun(config: &mut Map) {
    if !enabled(config, "tun") {
        config.remove("tun");
        return;
    }
    let Some(tun) = config.map_mut("tun") else { return };
    for key in ["auto-route", "auto-detect-interface"] {
        // On is the core's default.
        if tun.bool(key) != Some(false) {
            tun.remove(key);
        }
    }
    remove_unset(tun, &["auto-redirect", "strict-route", "disable-icmp-forwarding"]);
    // macOS accepts only its own names for a TUN.
    let refused = |name: &str| name.is_empty() || (cfg!(target_os = "macos") && !name.starts_with("utun"));
    if tun.str("device").is_some_and(refused) {
        tun.remove("device");
    }
    for key in ["dns-hijack", "route-exclude-address"] {
        if is_empty_list(tun, key) {
            tun.remove(key);
        }
    }
}

fn dns(config: &mut Map) {
    if !enabled(config, "dns") {
        config.remove("dns");
        return;
    }
    let Some(dns) = config.map_mut("dns") else { return };
    for key in [
        "fake-ip-range",
        "fake-ip-range6",
        "fake-ip-filter",
        "proxy-server-nameserver",
        "direct-nameserver",
        "nameserver",
    ] {
        if is_empty_list(dns, key) || is_empty_text(dns, key) {
            dns.remove(key);
        }
    }
    if dns.bool("respect-rules") == Some(false) {
        dns.remove("respect-rules");
    }
    if dns.map("nameserver-policy").is_some_and(Map::is_empty) {
        dns.remove("nameserver-policy");
    }
    dns.remove("fallback");
    dns.remove("fallback-filter");
}
