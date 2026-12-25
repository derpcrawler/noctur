//! `config.yaml`: the app's own settings.

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::defaults;
use crate::sysproxy::pac::is_old_default;
use crate::yaml::{Map, Node};

pub fn is_valid(map: &Map) -> bool {
    map.map("sysProxy").is_some()
}

/// Set in a new install until the user has chosen how Home looks.
pub const CHOOSE_HOME: &str = "chooseHome";

/// A copy of the app's settings. A setting that is missing or has the wrong type reads as its default.
#[derive(Debug, Clone, PartialEq)]
pub struct AppSettings(pub Map);

/// What Connect turns on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    Tun,
    SysProxy,
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Method::Tun => "tun",
            Method::SysProxy => "sysproxy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyKind {
    Manual,
    /// A PAC script served by Noctur.
    Auto,
}

/// The `sysProxy` setting.
#[derive(Debug, Clone, PartialEq)]
pub struct SysProxySettings {
    /// Whether System Proxy changes the system's proxy, or only opens the port.
    pub enable: bool,
    pub kind: ProxyKind,
    pub host: String,
    /// None for the built-in list.
    pub bypass: Option<Vec<String>>,
    /// None for the built-in script.
    pub pac_script: Option<String>,
}

impl SysProxySettings {
    /// Whether the system is pointed at the proxy's port: always in manual mode, and in PAC mode when the
    /// script names it. A script of the user's that does not name it is trusted to know where it points.
    pub fn needs_port(&self) -> bool {
        match self.kind {
            ProxyKind::Manual => true,
            ProxyKind::Auto => {
                self.pac_script.as_deref().is_none_or(|script| script.contains("%mixed-port%"))
            }
        }
    }
}

impl AppSettings {
    /// Any setting, for the interface. None when it is missing or has another type.
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_value(self.0.get(key)?.to_json()).ok()
    }

    /// A switch of the settings, with its default when it is not set.
    pub fn flag(&self, key: &str) -> bool {
        self.0.bool(key).unwrap_or_else(|| defaults::app().bool(key).unwrap_or(false))
    }

    fn text(&self, key: &str) -> Option<String> {
        self.0.str(key).filter(|s| !s.is_empty()).map(str::to_owned)
    }

    /// True for the core shipped or downloaded by Noctur, false for one the user chose on disk.
    pub fn own_core(&self) -> bool {
        self.0.str("core") != Some("system")
    }

    pub fn system_core(&self) -> Option<String> {
        self.text("systemCorePath")
    }

    pub fn downloaded_core(&self) -> Option<String> {
        self.text("downloadedCore")
    }

    pub fn proxy_mode(&self) -> bool {
        self.flag("proxyMode")
    }

    pub fn method(&self) -> Method {
        self.get("mainSwitchMode").unwrap_or(Method::Tun)
    }

    pub fn sys_proxy(&self) -> SysProxySettings {
        let empty = Map::new();
        let map = self.0.map("sysProxy").unwrap_or(&empty);
        let text = |key: &str| map.str(key).filter(|s| !s.is_empty()).map(str::to_owned);
        SysProxySettings {
            enable: map.bool("enable").unwrap_or(true),
            kind: if map.str("mode") == Some("auto") { ProxyKind::Auto } else { ProxyKind::Manual },
            host: text("host").unwrap_or_else(|| "127.0.0.1".into()),
            bypass: map.get("bypass").and_then(strings),
            pac_script: text("pacScript").filter(|script| !is_old_default(script)),
        }
    }

    pub fn control_dns(&self) -> bool {
        self.flag("controlDns")
    }

    pub fn control_sniffer(&self) -> bool {
        self.flag("controlSniff")
    }

    pub fn control_tun(&self) -> bool {
        self.flag("controlTun")
    }

    /// False when the user wants the system's DNS left alone while the TUN is on.
    pub fn tun_sets_dns(&self) -> bool {
        self.0.str("autoSetDNSMode") != Some("none")
    }

    /// Ports the user set in Settings; the others follow the profile.
    pub fn custom_ports(&self) -> Vec<String> {
        self.0.get("customPorts").and_then(strings).unwrap_or_default()
    }

    /// Whether a change of server or mode closes the connections it concerns.
    pub fn closes_connections(&self) -> bool {
        self.flag("autoCloseConnection")
    }

    /// One work folder per profile.
    pub fn separate_work_folders(&self) -> bool {
        self.flag("diffWorkDir")
    }

    pub fn hot_reload(&self) -> bool {
        self.flag("useHotReloadProfile")
    }

    pub fn safe_paths(&self) -> Vec<String> {
        self.0.get("safePaths").and_then(strings).unwrap_or_default()
    }

    /// The switches the core reads from its environment.
    pub fn core_switches(&self) -> [(&'static str, bool); 4] {
        [
            ("DISABLE_LOOPBACK_DETECTOR", self.flag("disableLoopbackDetector")),
            ("DISABLE_EMBED_CA", self.flag("disableEmbedCA")),
            ("DISABLE_SYSTEM_CA", self.flag("disableSystemCA")),
            ("DISABLE_NFTABLES", self.flag("disableNftables")),
        ]
    }

    pub fn core_priority(&self) -> Option<String> {
        self.text("mihomoCpuPriority")
    }

    pub fn connection_interval_ms(&self) -> u64 {
        self.0.i64("connectionInterval").and_then(|n| u64::try_from(n).ok()).filter(|n| *n > 0).unwrap_or(500)
    }

    pub fn delay_test_url(&self) -> Option<String> {
        self.text("delayTestUrl")
    }

    pub fn delay_test_timeout_ms(&self) -> Option<i64> {
        self.0.i64("delayTestTimeout")
    }

    pub fn user_agent(&self) -> Option<String> {
        self.text("userAgent")
    }

    pub fn expand_proxy_groups(&self) -> Option<bool> {
        self.0.bool("expandProxyGroups")
    }

    /// Days logs are kept. The app offers 1 and more; 0 or less, written by hand, would remove even today's
    /// logs at every start, so it counts as not set.
    pub fn max_log_days(&self) -> i64 {
        self.0.i64("maxLogDays").filter(|days| *days > 0).unwrap_or(7)
    }

    /// Stops the core while the computer has no network.
    pub fn network_detection(&self) -> bool {
        self.flag("networkDetection")
    }

    pub fn network_detection_bypass(&self) -> Vec<String> {
        self.0.get("networkDetectionBypass").and_then(strings).unwrap_or_default()
    }

    pub fn network_detection_seconds(&self) -> u64 {
        let seconds = self.0.i64("networkDetectionInterval").and_then(|n| u64::try_from(n).ok());
        seconds.filter(|n| *n > 0).unwrap_or(10)
    }
}

/// The texts of a list, numbers included; None for anything that is not a list.
pub(crate) fn strings(node: &Node) -> Option<Vec<String>> {
    let items = node.as_seq()?;
    Some(items.iter().filter_map(|item| item.as_scalar().map(|s| s.text.clone())).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::parse_map;

    // Guards against one bad value making the app unusable or taking the other settings with it.
    #[test]
    fn a_wrong_type_reads_as_the_default() {
        let settings = AppSettings(
            parse_map(
                "sysProxy: {enable: 'x', mode: 7, bypass: no}\nproxyMode: [1]\nmainSwitchMode: 5\n\
                 useHotReloadProfile: maybe\nconnectionInterval: -4\nmaxLogDays: 3\n",
            )
            .unwrap(),
        );
        let proxy = settings.sys_proxy();
        assert!(proxy.enable && proxy.kind == ProxyKind::Manual && proxy.bypass.is_none());
        assert!(!settings.proxy_mode());
        assert_eq!(settings.method(), Method::Tun);
        assert!(settings.hot_reload());
        assert_eq!(settings.connection_interval_ms(), 500);
        assert_eq!(settings.max_log_days(), 3);
    }

    // Guards against browsers that go past the proxy, by the default script an earlier version saved, and against
    // a changed script taken for that one.
    #[test]
    fn the_saved_old_default_script_is_the_new_default() {
        let saved = |last: &str| {
            let text = format!(
                "\nfunction FindProxyForURL(url, host) {{\n  return \"PROXY 127.0.0.1:%mixed-port%; SOCKS5 127.0.0.1:%mixed-port%; {last}\";\n}}\n"
            );
            let proxy: Map = [("pacScript", text.as_str())].into_iter().collect();
            AppSettings([("sysProxy", proxy)].into_iter().collect()).sys_proxy().pac_script
        };
        assert_eq!(saved("DIRECT;"), None);
        assert!(saved("PROXY 10.0.0.2:3128; DIRECT;").is_some());
        let edited = crate::sysproxy::pac::DEFAULT_SCRIPT.replace("%;\"", "%; DIRECT;\"");
        let proxy: Map = [("pacScript", edited.as_str())].into_iter().collect();
        assert_eq!(
            AppSettings([("sysProxy", proxy)].into_iter().collect()).sys_proxy().pac_script,
            Some(edited)
        );
    }
}
