//! What the core's API answers with. A field the core leaves out or sends as null reads as empty, so a
//! new core version cannot make a whole page fail.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer};

fn or_empty<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(from: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

/// A number of a provider's plan, which is the word of its server.
fn usage<'de, D: Deserializer<'de>>(from: D) -> Result<i64, D::Error> {
    Ok(Option::deserialize(from)?.and_then(crate::profile::usage_number).unwrap_or_default())
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Version {
    #[serde(deserialize_with = "or_empty")]
    pub version: String,
    #[serde(deserialize_with = "or_empty")]
    pub meta: bool,
}

/// The part of the running config Noctur reads.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct RunningConfig {
    #[serde(deserialize_with = "or_empty")]
    pub tun: RunningTun,
    #[serde(deserialize_with = "or_empty")]
    pub mode: String,
    /// The proxy port that is open, 0 for none. None when the core did not say.
    #[serde(rename = "mixed-port")]
    pub mixed_port: Option<u16>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct RunningTun {
    /// None when the core did not say.
    pub enable: Option<bool>,
    #[serde(deserialize_with = "or_empty")]
    pub device: String,
}

/// The result of one delay test; 0 ms stands for a failed one.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct DelayResult {
    #[serde(deserialize_with = "or_empty")]
    pub time: String,
    #[serde(deserialize_with = "or_empty")]
    pub delay: u32,
}

/// A server or a group.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Proxy {
    #[serde(deserialize_with = "or_empty")]
    pub name: String,
    #[serde(rename = "type", deserialize_with = "or_empty")]
    pub kind: String,
    #[serde(deserialize_with = "or_empty")]
    pub alive: bool,
    #[serde(deserialize_with = "or_empty")]
    pub udp: bool,
    #[serde(deserialize_with = "or_empty")]
    pub history: Vec<DelayResult>,
    #[serde(rename = "provider-name", deserialize_with = "or_empty")]
    pub provider: String,
    /// The members' names. Only a group has them.
    pub all: Option<Vec<String>>,
    /// The member a group uses.
    #[serde(deserialize_with = "or_empty")]
    pub now: String,
    /// The member the user pinned in an automatic group.
    #[serde(deserialize_with = "or_empty")]
    pub fixed: String,
    #[serde(deserialize_with = "or_empty")]
    pub hidden: bool,
    #[serde(deserialize_with = "or_empty")]
    pub icon: String,
    #[serde(rename = "testUrl")]
    pub test_url: Option<String>,
}

impl Proxy {
    pub fn is_group(&self) -> bool {
        self.all.is_some()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Proxies {
    #[serde(deserialize_with = "or_empty")]
    pub proxies: HashMap<String, Proxy>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ProxyProvider {
    #[serde(deserialize_with = "or_empty")]
    pub name: String,
    /// "HTTP", "File" or "Compatible" (the profile's own servers).
    #[serde(rename = "vehicleType", deserialize_with = "or_empty")]
    pub source: String,
    #[serde(deserialize_with = "or_empty")]
    pub proxies: Vec<Proxy>,
    #[serde(rename = "updatedAt")]
    pub updated_at: Option<String>,
    #[serde(rename = "subscriptionInfo")]
    pub traffic: Option<ProviderTraffic>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ProviderTraffic {
    #[serde(rename = "Upload", deserialize_with = "usage")]
    pub upload: i64,
    #[serde(rename = "Download", deserialize_with = "usage")]
    pub download: i64,
    #[serde(rename = "Total", deserialize_with = "usage")]
    pub total: i64,
    /// Seconds since 1970.
    #[serde(rename = "Expire", deserialize_with = "usage")]
    pub expire: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct RuleProvider {
    #[serde(deserialize_with = "or_empty")]
    pub name: String,
    #[serde(deserialize_with = "or_empty")]
    pub behavior: String,
    #[serde(deserialize_with = "or_empty")]
    pub format: String,
    #[serde(rename = "ruleCount", deserialize_with = "or_empty")]
    pub rule_count: u64,
    #[serde(rename = "vehicleType", deserialize_with = "or_empty")]
    pub source: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Rule {
    #[serde(rename = "type", deserialize_with = "or_empty")]
    pub kind: String,
    #[serde(deserialize_with = "or_empty")]
    pub payload: String,
    #[serde(deserialize_with = "or_empty")]
    pub proxy: String,
    /// The number of rules in a set; -1 for a single rule.
    #[serde(deserialize_with = "or_empty")]
    pub size: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Traffic {
    /// Bytes per second.
    #[serde(deserialize_with = "or_empty")]
    pub up: u64,
    #[serde(deserialize_with = "or_empty")]
    pub down: u64,
    #[serde(rename = "upTotal", deserialize_with = "or_empty")]
    pub up_total: u64,
    #[serde(rename = "downTotal", deserialize_with = "or_empty")]
    pub down_total: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Memory {
    #[serde(deserialize_with = "or_empty")]
    pub inuse: u64,
    #[serde(deserialize_with = "or_empty")]
    pub oslimit: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct LogLine {
    #[serde(rename = "type", deserialize_with = "or_empty")]
    pub level: String,
    #[serde(deserialize_with = "or_empty")]
    pub payload: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Connections {
    #[serde(rename = "uploadTotal", deserialize_with = "or_empty")]
    pub upload_total: u64,
    #[serde(rename = "downloadTotal", deserialize_with = "or_empty")]
    pub download_total: u64,
    #[serde(deserialize_with = "or_empty")]
    pub memory: u64,
    #[serde(deserialize_with = "or_empty")]
    pub connections: Vec<Connection>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Connection {
    #[serde(deserialize_with = "or_empty")]
    pub id: String,
    #[serde(deserialize_with = "or_empty")]
    pub metadata: ConnectionInfo,
    #[serde(deserialize_with = "or_empty")]
    pub upload: u64,
    #[serde(deserialize_with = "or_empty")]
    pub download: u64,
    #[serde(deserialize_with = "or_empty")]
    pub start: String,
    /// The server first, then the groups that led to it.
    #[serde(deserialize_with = "or_empty")]
    pub chains: Vec<String>,
    #[serde(deserialize_with = "or_empty")]
    pub rule: String,
    #[serde(rename = "rulePayload", deserialize_with = "or_empty")]
    pub rule_payload: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ConnectionInfo {
    #[serde(deserialize_with = "or_empty")]
    pub network: String,
    #[serde(rename = "type", deserialize_with = "or_empty")]
    pub kind: String,
    #[serde(rename = "sourceIP", deserialize_with = "or_empty")]
    pub source_ip: String,
    #[serde(rename = "sourcePort", deserialize_with = "or_empty")]
    pub source_port: String,
    #[serde(rename = "destinationIP", deserialize_with = "or_empty")]
    pub destination_ip: String,
    #[serde(rename = "destinationPort", deserialize_with = "or_empty")]
    pub destination_port: String,
    #[serde(rename = "sourceGeoIP", deserialize_with = "or_empty")]
    pub source_geo_ip: Vec<String>,
    #[serde(rename = "destinationGeoIP", deserialize_with = "or_empty")]
    pub destination_geo_ip: Vec<String>,
    #[serde(rename = "sourceIPASN", deserialize_with = "or_empty")]
    pub source_ip_asn: String,
    #[serde(rename = "destinationIPASN", deserialize_with = "or_empty")]
    pub destination_ip_asn: String,
    #[serde(rename = "inboundIP", deserialize_with = "or_empty")]
    pub inbound_ip: String,
    #[serde(rename = "inboundPort", deserialize_with = "or_empty")]
    pub inbound_port: String,
    #[serde(rename = "inboundName", deserialize_with = "or_empty")]
    pub inbound_name: String,
    #[serde(rename = "inboundUser", deserialize_with = "or_empty")]
    pub inbound_user: String,
    #[serde(deserialize_with = "or_empty")]
    pub host: String,
    #[serde(rename = "sniffHost", deserialize_with = "or_empty")]
    pub sniff_host: String,
    #[serde(rename = "dnsMode", deserialize_with = "or_empty")]
    pub dns_mode: String,
    #[serde(deserialize_with = "or_empty")]
    pub process: String,
    #[serde(rename = "processPath", deserialize_with = "or_empty")]
    pub process_path: String,
    #[serde(rename = "specialProxy", deserialize_with = "or_empty")]
    pub special_proxy: String,
    #[serde(rename = "specialRules", deserialize_with = "or_empty")]
    pub special_rules: String,
    #[serde(rename = "remoteDestination", deserialize_with = "or_empty")]
    pub remote_destination: String,
    #[serde(deserialize_with = "or_empty")]
    pub uid: u32,
    #[serde(deserialize_with = "or_empty")]
    pub dscp: u8,
}
