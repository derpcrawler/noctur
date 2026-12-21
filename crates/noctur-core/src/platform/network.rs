//! The computer's network interfaces.

use std::net::IpAddr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    pub name: String,
    pub address: IpAddr,
}

/// Every address of every interface that is up, the computer's own loopback left out.
pub fn interfaces() -> Vec<Interface> {
    let all = if_addrs::get_if_addrs().unwrap_or_default();
    all.into_iter()
        .filter(|interface| !interface.is_loopback())
        .map(|interface| Interface { address: interface.ip(), name: interface.name })
        .collect()
}

/// Whether one of the interfaces can carry traffic to a network. Tunnels do not count: the core's own TUN
/// keeps its address without any network behind it.
pub fn is_online(interfaces: &[Interface], ignored: &[String]) -> bool {
    const TUNNELS: [&str; 3] = ["utun", "mihomo", "Meta"];
    interfaces.iter().any(|interface| {
        let ignored = ignored.iter().map(String::as_str).chain(TUNNELS);
        !is_link_local(interface.address) && !ignored.into_iter().any(|name| interface.name.contains(name))
    })
}

/// An address an interface gives itself when nothing on the network does.
fn is_link_local(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_unicast_link_local(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a computer that counts as online through its own tunnel, or through the addresses
    // every interface gives itself.
    #[test]
    fn only_a_real_network_counts() {
        let interface =
            |name: &str, address: &str| Interface { name: name.into(), address: address.parse().unwrap() };
        let offline = [
            interface("en0", "fe80::1"),
            interface("en0", "169.254.3.4"),
            interface("utun4", "198.18.0.1"),
            interface("bridge100", "192.168.64.1"),
        ];
        assert!(!is_online(&offline, &["bridge".into()]));
        assert!(is_online(&offline, &[]));
        assert!(is_online(&[interface("en0", "10.0.0.2")], &[]));
    }
}
