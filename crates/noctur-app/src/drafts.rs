//! The System Proxy, TUN, DNS and Sniffer pages edit a copy of their settings, saved together with Save
//! as in 1.5. This is that copy, how it is read and written, and the checks of what is typed.

use noctur_core::settings::app::AppSettings;
use noctur_core::settings::core::CoreSettings;
use noctur_core::settings::defaults;
use noctur_core::yaml::{Map, Node};

/// The four pages that edit a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    SysProxy,
    Tun,
    Dns,
    Sniffer,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    Flag(bool),
    Text(String),
    List(Vec<String>),
    /// Name and value, as a DNS policy or a host: the value's parts are split by commas.
    Pairs(Vec<(String, String)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub sheet: Sheet,
    fields: Vec<(&'static str, Field)>,
    /// Something differs from what is saved.
    pub changed: bool,
}

impl Draft {
    fn new(sheet: Sheet, fields: Vec<(&'static str, Field)>) -> Self {
        Draft { sheet, fields, changed: false }
    }

    fn get(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|(name, _)| *name == key).map(|(_, field)| field)
    }

    pub fn flag(&self, key: &str) -> bool {
        matches!(self.get(key), Some(Field::Flag(true)))
    }

    pub fn text(&self, key: &str) -> &str {
        match self.get(key) {
            Some(Field::Text(text)) => text,
            _ => "",
        }
    }

    pub fn list(&self, key: &str) -> &[String] {
        match self.get(key) {
            Some(Field::List(list)) => list,
            _ => &[],
        }
    }

    pub fn pairs(&self, key: &str) -> &[(String, String)] {
        match self.get(key) {
            Some(Field::Pairs(pairs)) => pairs,
            _ => &[],
        }
    }

    pub fn set(&mut self, key: &'static str, field: Field) {
        match self.fields.iter_mut().find(|(name, _)| *name == key) {
            Some((_, old)) => *old = field,
            None => self.fields.push((key, field)),
        }
        self.changed = true;
    }

    /// Changes one entry of a list as 1.5's list does: one past the end adds it, and emptying it
    /// removes it.
    pub fn edit_item(&mut self, key: &'static str, at: usize, second: bool, text: String) {
        match self.get(key).cloned() {
            Some(Field::Pairs(mut pairs)) => {
                let mut pair = pairs.get(at).cloned().unwrap_or_default();
                if second {
                    pair.1 = text
                } else {
                    pair.0 = text
                }
                let empty = pair.0.trim().is_empty() && pair.1.trim().is_empty();
                match (at < pairs.len(), empty) {
                    (true, true) => {
                        pairs.remove(at);
                    }
                    (true, false) => pairs[at] = pair,
                    (false, false) => pairs.push(pair),
                    (false, true) => return,
                }
                self.set(key, Field::Pairs(pairs));
            }
            Some(Field::List(mut list)) => {
                match (at < list.len(), text.trim().is_empty()) {
                    (true, true) => {
                        list.remove(at);
                    }
                    (true, false) => list[at] = text,
                    (false, false) => list.push(text),
                    (false, true) => return,
                }
                self.set(key, Field::List(list));
            }
            _ => {}
        }
    }

    pub fn remove_item(&mut self, key: &'static str, at: usize) {
        match self.get(key).cloned() {
            Some(Field::Pairs(mut pairs)) if at < pairs.len() => {
                pairs.remove(at);
                self.set(key, Field::Pairs(pairs));
            }
            Some(Field::List(mut list)) if at < list.len() => {
                list.remove(at);
                self.set(key, Field::List(list));
            }
            _ => {}
        }
    }
}

/// A saved value, or the library's default for it.
fn at<'a>(saved: &'a Map, fallback: &'a Map, path: &[&str]) -> Option<&'a Node> {
    saved.at(path).or_else(|| fallback.at(path))
}

fn strings(node: Option<&Node>) -> Vec<String> {
    node.and_then(Node::as_seq)
        .map(|items| items.iter().filter_map(|item| item.as_scalar().map(|s| s.text.clone())).collect())
        .unwrap_or_default()
}

fn bool_at(saved: &Map, fallback: &Map, path: &[&str], default: bool) -> bool {
    at(saved, fallback, path).and_then(Node::as_bool).unwrap_or(default)
}

fn text_at(saved: &Map, fallback: &Map, path: &[&str], default: &str) -> String {
    at(saved, fallback, path).and_then(Node::as_scalar).map_or_else(|| default.to_owned(), |s| s.text.clone())
}

/// A map of names to one value or a list, as pairs with the list joined by commas.
fn pairs(node: Option<&Node>) -> Vec<(String, String)> {
    let Some(map) = node.and_then(Node::as_map) else { return Vec::new() };
    map.iter()
        .map(|(name, value)| {
            let value = match value.as_seq() {
                Some(_) => strings(Some(value)).join(","),
                None => value.as_scalar().map(|s| s.text.clone()).unwrap_or_default(),
            };
            (name.to_owned(), value)
        })
        .collect()
}

/// The copy a page edits, from the saved settings.
pub fn read(sheet: Sheet, app: &AppSettings, core: &CoreSettings) -> Draft {
    let fallback = defaults::core();
    let core = &core.0;
    let fields = match sheet {
        Sheet::SysProxy => {
            let proxy = app.0.map("sysProxy").cloned().unwrap_or_default();
            let bypass = proxy
                .get("bypass")
                .map(|list| strings(Some(list)))
                .unwrap_or_else(noctur_core::sysproxy::default_bypass);
            vec![
                ("enable", Field::Flag(proxy.bool("enable").unwrap_or(true))),
                ("host", Field::Text(proxy.str("host").unwrap_or_default().to_owned())),
                ("mode", Field::Text(proxy.str("mode").unwrap_or("manual").to_owned())),
                ("bypass", Field::List(bypass)),
                (
                    "pacScript",
                    Field::Text(
                        app.sys_proxy()
                            .pac_script
                            .unwrap_or_else(|| noctur_core::sysproxy::pac::DEFAULT_SCRIPT.to_owned()),
                    ),
                ),
            ]
        }
        Sheet::Tun => vec![
            ("stack", Field::Text(text_at(core, &fallback, &["tun", "stack"], "mixed").to_lowercase())),
            ("auto-route", Field::Flag(bool_at(core, &fallback, &["tun", "auto-route"], true))),
            (
                "auto-detect-interface",
                Field::Flag(bool_at(core, &fallback, &["tun", "auto-detect-interface"], true)),
            ),
            (
                "disable-icmp-forwarding",
                Field::Flag(bool_at(core, &fallback, &["tun", "disable-icmp-forwarding"], false)),
            ),
            ("strict-route", Field::Flag(bool_at(core, &fallback, &["tun", "strict-route"], false))),
            (
                "device",
                Field::Text(text_at(
                    core,
                    &fallback,
                    &["tun", "device"],
                    if cfg!(target_os = "macos") { "" } else { "mihomo" },
                )),
            ),
            ("mtu", Field::Text(text_at(core, &fallback, &["tun", "mtu"], "1500"))),
            ("dns-hijack", Field::Text(strings(at(core, &fallback, &["tun", "dns-hijack"])).join(","))),
            (
                "route-exclude-address",
                Field::List(strings(at(core, &fallback, &["tun", "route-exclude-address"]))),
            ),
        ],
        Sheet::Dns => {
            let list = |key: &str| Field::List(strings(at(core, &fallback, &["dns", key])));
            let flag = |key: &str| Field::Flag(bool_at(core, &fallback, &["dns", key], false));
            vec![
                ("ipv6", flag("ipv6")),
                (
                    "enhanced-mode",
                    Field::Text(text_at(core, &fallback, &["dns", "enhanced-mode"], "fake-ip")),
                ),
                (
                    "fake-ip-range",
                    Field::Text(text_at(core, &fallback, &["dns", "fake-ip-range"], "198.18.0.1/16")),
                ),
                ("fake-ip-range6", Field::Text(text_at(core, &fallback, &["dns", "fake-ip-range6"], ""))),
                ("fake-ip-filter", list("fake-ip-filter")),
                ("default-nameserver", list("default-nameserver")),
                ("nameserver", list("nameserver")),
                ("respect-rules", flag("respect-rules")),
                ("direct-nameserver", list("direct-nameserver")),
                ("proxy-server-nameserver", list("proxy-server-nameserver")),
                ("nameserver-policy", Field::Pairs(pairs(core.at(&["dns", "nameserver-policy"])))),
                ("use-system-hosts", flag("use-system-hosts")),
                ("use-hosts", flag("use-hosts")),
                ("hosts", Field::Pairs(pairs(core.get("hosts")))),
            ]
        }
        Sheet::Sniffer => {
            let list = |key: &str| Field::List(strings(at(core, &fallback, &["sniffer", key])));
            let ports = |kind: &str| {
                Field::Text(strings(at(core, &fallback, &["sniffer", "sniff", kind, "ports"])).join(","))
            };
            vec![
                (
                    "override-destination",
                    Field::Flag(bool_at(core, &fallback, &["sniffer", "override-destination"], false)),
                ),
                (
                    "force-dns-mapping",
                    Field::Flag(bool_at(core, &fallback, &["sniffer", "force-dns-mapping"], true)),
                ),
                ("parse-pure-ip", Field::Flag(bool_at(core, &fallback, &["sniffer", "parse-pure-ip"], true))),
                ("HTTP", ports("HTTP")),
                ("TLS", ports("TLS")),
                ("QUIC", ports("QUIC")),
                ("skip-domain", list("skip-domain")),
                ("force-domain", list("force-domain")),
                ("skip-dst-address", list("skip-dst-address")),
                ("skip-src-address", list("skip-src-address")),
            ]
        }
    };
    Draft::new(sheet, fields)
}

fn list_node(list: &[String]) -> Node {
    Node::Seq(list.iter().map(|item| Node::from(item.trim())).collect())
}

/// Comma-separated values as a list, ports as numbers where they are numbers.
fn comma_list(text: &str) -> Node {
    Node::Seq(
        text.split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<i64>().map_or_else(|_| Node::from(part), Node::from))
            .collect(),
    )
}

fn pairs_map(pairs: &[(String, String)]) -> Map {
    pairs
        .iter()
        .filter(|(name, value)| {
            !name.trim().is_empty() && value.split(',').any(|part| !part.trim().is_empty())
        })
        .map(|(name, value)| {
            let parts: Vec<String> =
                value.split(',').map(str::trim).filter(|part| !part.is_empty()).map(str::to_owned).collect();
            (name.trim().to_owned(), list_node(&parts))
        })
        .collect()
}

/// What Save writes: a patch of the app's settings or of the core's.
#[derive(Debug, Clone, PartialEq)]
pub enum Save {
    App(Map),
    Core(Map),
}

pub fn patch(draft: &Draft) -> Save {
    let d = draft;
    match d.sheet {
        Sheet::SysProxy => {
            let mut proxy = Map::new();
            proxy.set("enable", d.flag("enable"));
            proxy.set("host", d.text("host").trim());
            proxy.set("mode", d.text("mode"));
            proxy.set("bypass", list_node(d.list("bypass")));
            proxy.set("pacScript", d.text("pacScript"));
            let mut patch = Map::new();
            patch.set("sysProxy", proxy);
            Save::App(patch)
        }
        Sheet::Tun => {
            let mut tun = Map::new();
            tun.set("stack", d.text("stack"));
            tun.set("auto-route", d.flag("auto-route"));
            tun.set("auto-detect-interface", d.flag("auto-detect-interface"));
            tun.set("disable-icmp-forwarding", d.flag("disable-icmp-forwarding"));
            if !cfg!(target_os = "macos") {
                tun.set("strict-route", d.flag("strict-route"));
                tun.set("device", d.text("device").trim());
            }
            if let Ok(mtu) = d.text("mtu").trim().parse::<i64>() {
                tun.set("mtu", mtu);
            }
            tun.set("dns-hijack", comma_list(d.text("dns-hijack")));
            tun.set("route-exclude-address", list_node(d.list("route-exclude-address")));
            let mut patch = Map::new();
            patch.set("tun", tun);
            Save::Core(patch)
        }
        Sheet::Dns => {
            let mut dns = Map::new();
            for flag in ["ipv6", "respect-rules", "use-system-hosts", "use-hosts"] {
                dns.set(flag, d.flag(flag));
            }
            // Rules need a server for the proxies' own names, as in 1.5.
            if d.list("proxy-server-nameserver").is_empty() {
                dns.set("respect-rules", false);
            }
            for text in ["enhanced-mode", "fake-ip-range", "fake-ip-range6"] {
                dns.set(text, d.text(text).trim());
            }
            for list in [
                "fake-ip-filter",
                "default-nameserver",
                "nameserver",
                "direct-nameserver",
                "proxy-server-nameserver",
            ] {
                dns.set(list, list_node(d.list(list)));
            }
            dns.set("nameserver-policy", pairs_map(d.pairs("nameserver-policy")));
            let mut patch = Map::new();
            patch.set("dns", dns);
            if d.flag("use-hosts") && !d.pairs("hosts").is_empty() {
                patch.set("hosts", pairs_map(d.pairs("hosts")));
            }
            Save::Core(patch)
        }
        Sheet::Sniffer => {
            let mut sniff = Map::new();
            for kind in ["HTTP", "TLS", "QUIC"] {
                let mut entry = Map::new();
                entry.set("ports", comma_list(d.text(kind)));
                if kind == "HTTP" {
                    entry.set("override-destination", d.flag("override-destination"));
                }
                sniff.set(kind, entry);
            }
            let mut sniffer = Map::new();
            for flag in ["override-destination", "force-dns-mapping", "parse-pure-ip"] {
                sniffer.set(flag, d.flag(flag));
            }
            sniffer.set("sniff", sniff);
            // 1.5 shows the two address lists but leaves them out when it saves.
            for list in ["skip-domain", "force-domain", "skip-dst-address", "skip-src-address"] {
                sniffer.set(list, list_node(d.list(list)));
            }
            let mut patch = Map::new();
            patch.set("sniffer", sniffer);
            Save::Core(patch)
        }
    }
}

// The checks of 1.5's DNS page.

fn is_ipv4(text: &str) -> bool {
    text.parse::<std::net::Ipv4Addr>().is_ok()
}

fn is_ipv6(text: &str) -> bool {
    text.parse::<std::net::Ipv6Addr>().is_ok()
}

/// An address or a range of them, which the core gets as a range. Empty passes.
pub fn is_range(text: &str) -> bool {
    text.trim().is_empty() || noctur_core::config::address_range(text).is_some()
}

/// The same for several with commas between them.
pub fn are_ranges(text: &str) -> bool {
    text.split(',').all(is_range)
}

/// What the sniffer leaves out: a range, or a list of the core's own such as "geoip:cn".
pub fn is_sniffer_range(text: &str) -> bool {
    let named = |kind: &str| text.trim().strip_prefix(kind).is_some_and(|name| !name.trim().is_empty());
    is_range(text) || named("geoip:") || named("rule-set:")
}

/// Ports with commas between them, each a number or a range such as "8080-8880".
pub fn are_ports(text: &str) -> bool {
    let port = |text: &str| text.trim().parse::<u16>().is_ok();
    let one =
        |part: &str| part.split_once('-').map_or_else(|| port(part), |(from, to)| port(from) && port(to));
    text.split(',').filter(|part| !part.trim().is_empty()).all(one)
}

/// Where a custom host leads: one or more addresses, or one other domain, or "lan" for this computer's own.
pub fn is_host_target(text: &str) -> bool {
    let parts: Vec<&str> = text.split(',').map(str::trim).filter(|part| !part.is_empty()).collect();
    let address = |part: &&str| part.parse::<std::net::IpAddr>().is_ok();
    match parts[..] {
        [one] => address(&one) || one == "lan" || (one.contains('.') && !one.contains(char::is_whitespace)),
        _ => parts.iter().all(address),
    }
}

/// "198.18.0.1/16"; `six` for IPv6. Empty passes.
pub fn is_cidr(text: &str, six: bool) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return true;
    }
    let Some((address, bits)) = text.split_once('/') else { return false };
    let Ok(bits) = bits.parse::<u8>() else { return false };
    if six { is_ipv6(address) && bits <= 128 } else { is_ipv4(address) && bits <= 32 }
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .split('.')
            .all(|label| !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

/// A domain as mihomo matches it: "*", "+.lan", ".lan", "time.*.com", "rule-set:name", "geosite:name".
pub fn is_domain_pattern(text: &str) -> bool {
    let text = text.trim();
    if let Some((kind, name)) = text.split_once(':')
        && (kind == "rule-set" || kind == "geosite")
    {
        return !name.is_empty();
    }
    if text == "*" {
        return true;
    }
    if let Some(name) = text.strip_prefix("+.").or_else(|| text.strip_prefix('.')) {
        return is_name(name);
    }
    if text.contains('*') {
        return text.split('.').all(|label| {
            label == "*"
                || (!label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        });
    }
    is_name(text)
}

fn is_host(host: &str, ip_only: bool) -> bool {
    if host.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return is_ipv4(host);
    }
    if let Some(inner) = host.strip_prefix('[').and_then(|host| host.strip_suffix(']')) {
        return is_ipv6(inner);
    }
    !ip_only && is_name(host)
}

/// A DNS server as mihomo takes it; `ip_only` for the base servers, which resolve the others' names.
pub fn is_dns_server(text: &str, ip_only: bool) -> bool {
    let text = text.trim();
    let (server, params) = match text.split_once('#') {
        Some((server, params)) => (server, Some(params)),
        None => (text, None),
    };
    if server.is_empty() {
        return false;
    }
    if let Some(params) = params {
        const FLAGS: [&str; 5] = ["ecs-override", "h3", "skip-cert-verify", "disable-ipv4", "disable-ipv6"];
        let parts: Vec<&str> = params.split('&').map(str::trim).filter(|part| !part.is_empty()).collect();
        if parts.is_empty() {
            return false;
        }
        for part in parts {
            let fine = match part.split_once('=') {
                Some((key, value)) if FLAGS.contains(&key) => value == "true" || value == "false",
                Some(("ecs", value)) => {
                    !value.is_empty()
                        && value.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:".contains(c))
                }
                Some(_) => false,
                // A proxy or group to send the queries through, whose name can hold any sign.
                None => !part.contains(char::is_control),
            };
            if !fine {
                return false;
            }
        }
    }
    let lower = server.to_lowercase();
    if lower == "system" || lower == "system://" {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("dhcp://") {
        return !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
    }
    if let Some(code) = lower.strip_prefix("rcode://") {
        return ["success", "format_error", "server_failure", "name_error", "not_implemented", "refused"]
            .contains(&code);
    }
    let (host_port, scheme) = match server.split_once("://") {
        Some((scheme, rest)) => {
            let scheme = scheme.to_lowercase();
            if !["udp", "tcp", "tls", "quic", "http", "https"].contains(&scheme.as_str()) {
                return false;
            }
            (rest.split('/').next().unwrap_or_default(), Some(scheme))
        }
        None => (server, None),
    };
    // A port after the last colon, unless that colon is inside an IPv6 address in brackets.
    let colon = match host_port.rfind(':') {
        // "[::1]:53" has its port after the bracket; "[::1]" has none.
        Some(at) if host_port.starts_with('[') => host_port.find(']').filter(|close| at > *close).map(|_| at),
        other => other,
    };
    let (host, port) = match colon {
        Some(at) => (&host_port[..at], Some(&host_port[at + 1..])),
        None => (host_port, None),
    };
    if let Some(port) = port
        && !(scheme.as_deref().is_some_and(|scheme| scheme.starts_with("http")) && port.is_empty())
        && port.parse::<u16>().ok().filter(|port| *port > 0).is_none()
    {
        return false;
    }
    !host.is_empty() && is_host(host, ip_only)
}

/// Whether Save may write the page: every entry of it reads as mihomo takes it.
pub fn problems(draft: &Draft) -> bool {
    let d = draft;
    match d.sheet {
        Sheet::Dns => {
            let fake = d.text("enhanced-mode") == "fake-ip";
            (fake && !is_cidr(d.text("fake-ip-range"), false))
                || (fake && d.flag("ipv6") && !is_cidr(d.text("fake-ip-range6"), true))
                || (fake && !d.list("fake-ip-filter").iter().all(|item| is_domain_pattern(item)))
                || !d.list("default-nameserver").iter().all(|item| is_dns_server(item, true))
                || ["nameserver", "direct-nameserver", "proxy-server-nameserver"]
                    .iter()
                    .any(|key| !d.list(key).iter().all(|item| is_dns_server(item, false)))
                || !d.pairs("nameserver-policy").iter().all(|(name, servers)| {
                    is_domain_pattern(name)
                        && servers
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .all(|s| is_dns_server(s, false))
                })
                || (d.flag("use-hosts")
                    && !d
                        .pairs("hosts")
                        .iter()
                        .all(|(name, to)| is_domain_pattern(name) && is_host_target(to)))
        }
        Sheet::Tun => {
            (!d.text("mtu").trim().is_empty() && d.text("mtu").trim().parse::<u16>().is_err())
                || !d.list("route-exclude-address").iter().all(|item| is_range(item))
        }
        Sheet::Sniffer => {
            ["HTTP", "TLS", "QUIC"].iter().any(|kind| !are_ports(d.text(kind)))
                || ["skip-dst-address", "skip-src-address"]
                    .iter()
                    .any(|key| !d.list(key).iter().all(|item| is_sniffer_range(item)))
        }
        Sheet::SysProxy => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against saving a DNS server mihomo refuses, which would leave the core without DNS, and
    // against refusing ones it takes.
    #[test]
    fn dns_servers_are_checked_as_mihomo_reads_them() {
        for good in [
            "tls://223.5.5.5",
            "https://doh.pub/dns-query",
            "8.8.8.8:53",
            "system",
            "dhcp://en0",
            "quic://dns.adguard.com",
            "tls://1.1.1.1#Proxy",
            "tls://1.1.1.1#🇩🇪 DE (fast)&h3=true",
            "[2001:db8::1]:53",
            "rcode://refused",
        ] {
            assert!(is_dns_server(good, false), "{good}");
        }
        for bad in [
            "",
            "ftp://1.1.1.1",
            "1.1.1.1:99999",
            "tls://",
            "8.8.8.8#",
            "dhcp://",
            "tls://1.1.1.1#h3=yes",
            "999.1.1.1",
        ] {
            assert!(!is_dns_server(bad, false), "{bad}");
        }
        // A base server resolves the others' names, so it must be an address.
        assert!(is_dns_server("tls://223.5.5.5", true));
        assert!(!is_dns_server("tls://dns.alidns.com", true));
        assert!(!is_dns_server("https://doh.pub/dns-query", true));
    }

    // Guards against a port or a custom host with which mihomo refuses the whole config, and against refusing
    // what it takes.
    #[test]
    fn ports_and_hosts_are_checked_as_mihomo_reads_them() {
        for (good, bad) in [("80, 8080-8880", "80-"), ("", "abc"), ("443", "80/81"), ("80 - 90,", "-5")] {
            assert!(are_ports(good) && !are_ports(bad), "{good} {bad}");
        }
        for good in ["1.2.3.4", "::1", "1.2.3.4, 5.6.7.8", "example.com", "a_b.com", "lan", ""] {
            assert!(is_host_target(good), "{good}");
        }
        for bad in ["localhost", "exa mple", "1.2.3.4, example.com"] {
            assert!(!is_host_target(bad), "{bad}");
        }
        assert!(!is_sniffer_range("rule-set:") && is_sniffer_range("geoip:cn"));
    }

    // Guards against domain patterns mihomo takes being refused, and broken ones being saved.
    #[test]
    fn domain_patterns_follow_mihomo() {
        for good in ["*", "+.lan", ".local", "time.*.com", "rule-set:ads", "geosite:cn", "example.com"] {
            assert!(is_domain_pattern(good), "{good}");
        }
        for bad in ["", "+.", "rule-set:", "exa mple.com", "a..b"] {
            assert!(!is_domain_pattern(bad), "{bad}");
        }
    }

    // Guards against 1.5's loss of the two address lists of Sniffer, which it shows but does not save.
    #[test]
    fn sniffer_saves_its_address_lists() {
        let draft = read(Sheet::Sniffer, &AppSettings(Map::new()), &CoreSettings(Map::new()));
        let Save::Core(patch) = patch(&draft) else { panic!("the sniffer is a core setting") };
        let sniffer = patch.map("sniffer").unwrap();
        assert!(!strings(sniffer.get("skip-dst-address")).is_empty());
        assert!(sniffer.get("skip-src-address").is_some());
    }

    // Guards against list editing that loses or duplicates entries: one past the end adds, emptying
    // removes, and an empty new entry adds nothing.
    #[test]
    fn a_list_grows_and_shrinks_as_typed() {
        let mut draft = Draft::new(Sheet::Sniffer, vec![("force-domain", Field::List(vec!["a.com".into()]))]);
        draft.edit_item("force-domain", 1, false, "b".into());
        draft.edit_item("force-domain", 1, false, "b.com".into());
        draft.edit_item("force-domain", 2, false, " ".into());
        assert_eq!(draft.list("force-domain"), ["a.com", "b.com"]);
        draft.edit_item("force-domain", 0, false, String::new());
        assert_eq!(draft.list("force-domain"), ["b.com"]);
        assert!(draft.changed);
    }

    // Guards against a DNS policy or host list written in a shape mihomo does not read: each name with
    // the list of its values.
    #[test]
    fn pairs_are_saved_as_names_with_lists() {
        let mut draft = read(Sheet::Dns, &AppSettings(Map::new()), &CoreSettings(Map::new()));
        draft.edit_item("nameserver-policy", 0, false, "+.cn".into());
        draft.edit_item("nameserver-policy", 0, true, "223.5.5.5, 119.29.29.29".into());
        let Save::Core(patch) = patch(&draft) else { panic!("DNS is a core setting") };
        let policy = patch.at(&["dns", "nameserver-policy", "+.cn"]);
        assert_eq!(strings(policy), ["223.5.5.5", "119.29.29.29"]);
        // No server for the proxies' names: rules cannot be respected.
        assert_eq!(patch.at(&["dns", "respect-rules"]).and_then(Node::as_bool), Some(false));
    }
}
