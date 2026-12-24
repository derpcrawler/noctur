//! The system's DNS on macOS while the TUN is on.
//!
//! With `tun.dns-mode: native` the core adds a resolver for every name no other resolver claims, at an
//! address inside the tunnel, and macOS removes it when the TUN closes or the core exits. Without it a
//! DNS server on the local network is reached past the tunnel: names leak to it, blocked names fail
//! before mihomo sees a connection, and answers suit the Mac's location instead of the proxy's.
//!
//! mihomo's `system` nameserver reads /etc/resolv.conf, which then lists only the TUN's address. mihomo
//! skips that address, so `system` would have no server left and every name sent to it would fail (mihomo
//! issue 3420). While the TUN sets the DNS, public servers stand in for `system`.
//!
//! With the TUN off /etc/resolv.conf holds the network's own DNS, and the config stays as it is.

use std::collections::HashSet;

use crate::yaml::{Map, Node};

/// Plain servers that do not make macOS switch to their encrypted DNS, which would bypass the tunnel.
const STAND_IN: [&str; 2] = ["77.88.8.8", "77.88.8.1"];

const SERVER_LISTS: [&str; 5] =
    ["default-nameserver", "nameserver", "fallback", "proxy-server-nameserver", "direct-nameserver"];
const POLICIES: [&str; 2] = ["nameserver-policy", "proxy-server-nameserver-policy"];

/// Turns on the TUN's own DNS, unless the profile chose a mode itself.
pub fn apply(config: &mut Map) {
    let Some(tun) = config.map_mut("tun") else { return };
    if !tun.truthy("enable") {
        return;
    }
    if !tun.truthy("dns-mode") {
        tun.set("dns-mode", "native");
    }
    if tun.str("dns-mode") == Some("disabled") {
        return;
    }
    let Some(dns) = config.map_mut("dns") else { return };
    for key in SERVER_LISTS {
        if let Some(Node::Seq(servers)) = dns.get_mut(key) {
            replace_system(servers);
        }
    }
    for key in POLICIES {
        for (_, servers) in dns.map_mut(key).into_iter().flat_map(Map::iter_mut) {
            match servers {
                Node::Seq(servers) => replace_system(servers),
                single if is_system(single) => *single = Node::from(STAND_IN.to_vec()),
                _ => {}
            }
        }
    }
}

fn is_system(server: &Node) -> bool {
    server.as_str().is_some_and(|s| {
        let s = s.trim().to_ascii_lowercase();
        s == "system" || s.starts_with("system://")
    })
}

fn replace_system(servers: &mut Vec<Node>) {
    if !servers.iter().any(is_system) {
        return;
    }
    let mut out: Vec<Node> = Vec::new();
    let mut seen = HashSet::new();
    for server in servers.drain(..) {
        let replacement = if is_system(&server) { STAND_IN.map(Node::from).to_vec() } else { vec![server] };
        for server in replacement {
            if seen.insert(server.clone()) {
                out.push(server);
            }
        }
    }
    *servers = out;
}
