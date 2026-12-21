//! IPv6 through the tunnel on a network without IPv6.
//!
//! mihomo turns IPv6 off at start when no interface has a global IPv6 address: the TUN gets no IPv6
//! address, so no app reaches IPv6 although the server has it. The core is started with
//! SKIP_SYSTEM_IPV6_CHECK (`core::process`), which keeps the TUN's address. In fake-ip mode the core
//! answers every AAAA query itself, with nothing unless a fake IPv6 range is set, so the range is added
//! here.

use crate::yaml::Map;

/// The range of mihomo's documentation (docs/config.yaml).
const FAKE_IP_RANGE6: &str = "fdfe:dcba:9876::1/64";

/// Adds the range to a fake-ip DNS config that has none, unless IPv6 is turned off.
pub fn add_fake_range(config: &mut Map) {
    let off = config.bool("ipv6") == Some(false);
    let Some(dns) = config.map_mut("dns") else { return };
    if dns.truthy("enable")
        && dns.str("enhanced-mode") == Some("fake-ip")
        && !off
        && dns.bool("ipv6") != Some(false)
        && !dns.truthy("fake-ip-range6")
    {
        dns.set("fake-ip-range6", FAKE_IP_RANGE6);
    }
}
