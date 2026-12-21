//! `mihomo.yaml`: the core settings the user changes in Noctur. They are merged over the profile when the
//! core's config is built (`config::generate`).

use super::app::AppSettings;
use super::defaults;
use crate::yaml::{Map, Node};

pub fn is_valid(map: &Map) -> bool {
    !map.is_empty()
}

/// How the core chooses the way of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Rule,
    /// Everything through one group.
    Global,
    /// Nothing through the proxy.
    Direct,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Rule => "rule",
            Mode::Global => "global",
            Mode::Direct => "direct",
        }
    }
}

/// A copy of the core settings.
#[derive(Debug, Clone, PartialEq)]
pub struct CoreSettings(pub Map);

impl CoreSettings {
    pub fn tun(&self) -> bool {
        self.0.map("tun").is_some_and(|tun| tun.bool("enable") == Some(true))
    }

    pub fn mode(&self) -> Mode {
        match self.0.str("mode") {
            Some("global") => Mode::Global,
            Some("direct") => Mode::Direct,
            _ => Mode::Rule,
        }
    }

    /// Changes the settings. Sections the user left to the profile (DNS, sniffer, TUN) are not kept
    /// here, except whether the TUN is on and which addresses it leaves out.
    pub fn patch(&mut self, patch: &Map, app: &AppSettings) {
        let ours = &mut self.0;
        let mut patch = patch.clone();

        if !app.control_dns() {
            ours.remove("dns");
            ours.remove("hosts");
        } else if ours.at(&["dns", "ipv6"]).is_none() {
            restore(ours, "dns");
        }

        if !app.control_sniffer() {
            ours.remove("sniffer");
        } else if !ours.contains("sniffer") {
            restore(ours, "sniffer");
        }

        if !app.control_tun() {
            let on = |map: &Map| map.at(&["tun", "enable"]).and_then(Node::as_bool);
            let enable = on(&patch).or_else(|| on(ours)).unwrap_or(false);
            let mut tun = Map::new();
            tun.set("enable", enable);
            if patch.contains("tun") {
                patch.set("tun", tun.clone());
            }
            if let Some(excluded) = ours.at(&["tun", "route-exclude-address"]) {
                tun.set("route-exclude-address", excluded.clone());
            }
            ours.set("tun", tun);
        } else if !ours.contains("tun") {
            restore(ours, "tun");
        }

        // A policy and a host list are replaced as a whole, so removed entries go away.
        if let Some(policy) = patch.at(&["dns", "nameserver-policy"]).cloned() {
            if ours.map("dns").is_none() {
                ours.set("dns", Map::new());
            }
            if let Some(dns) = ours.map_mut("dns") {
                dns.set("nameserver-policy", policy);
            }
        }
        match patch.at(&["dns", "use-hosts"]).map(Node::is_truthy) {
            Some(true) => {
                ours.remove("hosts");
            }
            // The core applies the host list even with use-hosts off.
            Some(false) => {
                ours.remove("hosts");
                patch.remove("hosts");
            }
            None => {}
        }
        ours.merge(&patch);
    }
}

fn restore(map: &mut Map, key: &str) {
    if let Some(value) = defaults::core().remove(key) {
        map.set(key, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::parse_map;

    fn patched(saved: &str, patch: &str, app: &str) -> serde_json::Value {
        let mut settings = CoreSettings(parse_map(saved).unwrap());
        settings.patch(&parse_map(patch).unwrap(), &AppSettings(parse_map(app).unwrap()));
        Node::Map(settings.0).to_json()
    }

    const ALL: &str = "controlDns: true\ncontrolSniff: true\ncontrolTun: true\n";

    // Guards against the core still using a host list the user turned off, and against entries the
    // user removed from a list coming back.
    #[test]
    fn hosts_and_policies_are_replaced_not_merged() {
        let saved = "dns: {ipv6: true, use-hosts: true, nameserver-policy: {a: x, b: y}}\nsniffer: {enable: true}\n\
                     tun: {enable: false}\nhosts: {old.com: 1.1.1.1}\n";
        let off = patched(saved, "dns: {use-hosts: false}\nhosts: {old.com: 1.1.1.1}\n", ALL);
        assert!(off.get("hosts").is_none());
        let on = patched(
            saved,
            "dns: {use-hosts: true, nameserver-policy: {b: z}}\nhosts: {new.com: 2.2.2.2}\n",
            ALL,
        );
        assert_eq!(on["hosts"], serde_json::json!({"new.com": "2.2.2.2"}));
        assert_eq!(on["dns"]["nameserver-policy"], serde_json::json!({"b": "z"}));
    }

    // Guards against turning the TUN on writing TUN settings the user left to the profile, or
    // losing the addresses the user keeps outside the TUN.
    #[test]
    fn the_tun_switch_is_kept_without_the_rest() {
        let saved =
            "tun: {enable: false, mtu: 1400, route-exclude-address: [10.0.0.0/8]}\ndns: {a: 1}\nmode: rule\n";
        assert_eq!(
            patched(saved, "tun: {enable: true, mtu: 9000}\ndns: {enable: true}\n", "controlTun: false\n"),
            serde_json::json!({
                "tun": {"enable": true, "route-exclude-address": ["10.0.0.0/8"]},
                "dns": {"enable": true},
                "mode": "rule"
            })
        );
    }

    // Guards against empty DNS, sniffer or TUN settings after the user takes them over.
    #[test]
    fn taking_over_a_section_starts_from_the_defaults() {
        let all = patched("mode: rule\ndns: {enable: true}\n", "mode: global\n", ALL);
        let defaults = Node::Map(defaults::core()).to_json();
        for section in ["dns", "sniffer", "tun"] {
            assert_eq!(all[section], defaults[section]);
        }
    }
}
