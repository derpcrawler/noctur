//! Which ports the core listens on.

use crate::settings::app::AppSettings;
use crate::settings::core::CoreSettings;
use crate::settings::defaults;
use crate::yaml::Map;

pub const MIXED_PORT: &str = "mixed-port";
pub const PORT_KEYS: [&str; 5] = ["port", "socks-port", "redir-port", "tproxy-port", MIXED_PORT];

/// One port and where it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Port {
    pub key: &'static str,
    /// The port the core gets; 0 for none.
    pub value: u16,
    /// The port the profile declares.
    pub in_profile: Option<u16>,
    /// True when the profile's port is used. A port the user set in Settings is used instead.
    pub from_profile: bool,
}

pub fn ports(profile: &Map, core: &CoreSettings, app: &AppSettings) -> [Port; 5] {
    let custom = app.custom_ports();
    let defaults = defaults::core();
    let read = |map: &Map, key: &str| map.i64(key).and_then(|n| u16::try_from(n).ok());
    PORT_KEYS.map(|key| {
        let in_profile = read(profile, key).filter(|port| *port > 0);
        let used = in_profile.filter(|_| !custom.iter().any(|c| c == key));
        let own = || read(&core.0, key).or_else(|| read(&defaults, key)).unwrap_or(0);
        Port { key, value: used.unwrap_or_else(own), in_profile, from_profile: used.is_some() }
    })
}

pub fn mixed_port(profile: &Map, core: &CoreSettings, app: &AppSettings) -> u16 {
    ports(profile, core, app).into_iter().find(|p| p.key == MIXED_PORT).map_or(0, |p| p.value)
}
