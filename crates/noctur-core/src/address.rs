//! The address tiles on Home.
//!
//! "Your IP" asks ipwho.is, and ipinfo.io when that fails; "Proxy IP" asks ip.sb. Each tile's IPv6 line
//! asks a host that has only an IPv6 address, so it answers only where IPv6 works. The rules here, put
//! first in the core's config, send the direct lookups past the proxy and the others through the main
//! group, so each tile shows what it says whatever the profile's own rules do with these hosts.

use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::main_group;
use crate::yaml::Map;

const WHO: &str = "ipwho.is";
const IPV4: &str = "api4.ipify.org";
const IPV6: &str = "api6.ipify.org";
/// Not behind Cloudflare, whose addresses some networks cut off now and then.
const FALLBACK: &str = "ipinfo.io";
const PROXIED: &str = "api-ipv4.ip.sb";
const PROXIED_IPV6: &str = "api-ipv6.ip.sb";
/// The largest answer that is read. A real one has about a kilobyte.
const MAX_BYTES: usize = 64 * 1024;

pub fn rules(profile: &Map) -> Vec<String> {
    let mut rules: Vec<String> =
        [WHO, IPV4, IPV6, FALLBACK].iter().map(|host| format!("DOMAIN,{host},DIRECT")).collect();
    // A group name with a comma cannot be written in a rule; the profile's rules decide then.
    if let Some(group) = main_group(profile).filter(|name| !name.contains(',')) {
        rules.extend([PROXIED, PROXIED_IPV6].iter().map(|host| format!("DOMAIN,{host},{group}")));
    }
    rules
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AddressInfo {
    pub ip: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipv6: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    /// The English name, or only the two-letter code when the service gives no name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// The flag as an emoji.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag: Option<String>,
}

#[derive(Debug, Clone, thiserror::Error, PartialEq)]
#[error("{0}")]
pub struct LookupError(pub(crate) String);

/// The address sites see without the proxy.
pub async fn your_ip(http: &Client) -> Result<AddressInfo, LookupError> {
    match from_who(http).await {
        Ok(info) => Ok(info),
        Err(_) => {
            let answer = json(http, &format!("https://{FALLBACK}/json"), 10).await?;
            read_fallback(&answer).ok_or_else(no_address)
        }
    }
}

/// The address sites see behind the proxy.
pub async fn proxy_ip(http: &Client) -> Result<AddressInfo, LookupError> {
    let answer = json(http, &format!("https://{PROXIED}/geoip"), 10).await?;
    read_proxied(&answer).ok_or_else(no_address)
}

/// The IPv6 address of either side; None when the network has none.
pub async fn ipv6(http: &Client, proxied: bool) -> Option<String> {
    // A network without IPv6 never answers, so the wait is short.
    let ip = if proxied {
        text(http, &format!("https://{PROXIED_IPV6}/ip"), 5).await.ok()?.trim().to_owned()
    } else {
        field(&json(http, &format!("https://{IPV6}/?format=json"), 5).await.ok()?, "ip")?
    };
    ip.parse::<std::net::Ipv6Addr>().is_ok().then_some(ip)
}

async fn from_who(http: &Client) -> Result<AddressInfo, LookupError> {
    let answer = json(http, &format!("https://{WHO}/"), 5).await?;
    let mut info = read_who(&answer).ok_or_else(no_address)?;
    if info.ip.contains(':') {
        // It answered over IPv6, so the IPv4 address comes from a host that has only that.
        let v4 = json(http, &format!("https://{IPV4}/?format=json"), 10).await?;
        if let Some(ip) = field(&v4, "ip") {
            info.ipv6 = Some(std::mem::replace(&mut info.ip, ip));
        }
    }
    Ok(info)
}

fn no_address() -> LookupError {
    LookupError("no address in the answer".into())
}

async fn text(http: &Client, url: &str, seconds: u64) -> Result<String, LookupError> {
    let failed = |e: reqwest::Error| LookupError(crate::http::describe(&e));
    let request = http.get(url).timeout(Duration::from_secs(seconds));
    let answer = request.send().await.and_then(|r| r.error_for_status()).map_err(failed)?;
    let too_long = || LookupError("the answer is too long".into());
    let body =
        crate::profile::capped(answer, MAX_BYTES).await.map_err(|e| e.map_or_else(too_long, failed))?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

async fn json(http: &Client, url: &str, seconds: u64) -> Result<Value, LookupError> {
    let body = text(http, url, seconds).await?;
    serde_json::from_str(&body).map_err(|e| LookupError(e.to_string()))
}

fn field(answer: &Value, name: &str) -> Option<String> {
    answer[name].as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

fn read_who(answer: &Value) -> Option<AddressInfo> {
    if answer["success"] == Value::Bool(false) {
        return None;
    }
    let connection = &answer["connection"];
    Some(AddressInfo {
        ip: field(answer, "ip")?,
        ipv6: None,
        provider: field(connection, "isp").or_else(|| field(connection, "org")),
        city: field(answer, "city"),
        country: field(answer, "country"),
        flag: field(answer, "country_code").and_then(|code| flag(&code)),
    })
}

fn read_proxied(answer: &Value) -> Option<AddressInfo> {
    Some(AddressInfo {
        ip: field(answer, "ip")?,
        ipv6: None,
        provider: field(answer, "isp").or_else(|| field(answer, "organization")),
        city: field(answer, "city"),
        country: field(answer, "country"),
        flag: field(answer, "country_code").and_then(|code| flag(&code)),
    })
}

/// ipinfo.io gives the country as a code and the provider after its network number, as in
/// "AS64500 Example Telecom".
fn read_fallback(answer: &Value) -> Option<AddressInfo> {
    let provider = field(answer, "org").map(|org| match org.split_once(' ') {
        Some((number, name)) if number.strip_prefix("AS").is_some_and(|n| n.parse::<u32>().is_ok()) => {
            name.trim().to_owned()
        }
        _ => org,
    });
    let country = field(answer, "country");
    Some(AddressInfo {
        ip: field(answer, "ip")?,
        ipv6: None,
        provider,
        city: field(answer, "city"),
        flag: country.as_deref().and_then(flag),
        country,
    })
}

/// The flag emoji of a two-letter country code.
fn flag(code: &str) -> Option<String> {
    let letters = code.len() == 2 && code.chars().all(|c| c.is_ascii_alphabetic());
    letters.then(|| {
        code.to_ascii_uppercase()
            .chars()
            .filter_map(|c| char::from_u32(0x1F1E6 + c as u32 - 'A' as u32))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a lookup service filling the memory with an endless answer.
    #[tokio::test]
    async fn a_long_answer_is_refused() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let mut stream = listener.accept().await.unwrap().0;
            let _ = stream.read(&mut [0; 4096]).await;
            // Without a length: the answer ends with the connection.
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n").await;
            let _ = stream.write_all(&[b' '; 100 * 1024]).await;
        });
        let http = crate::http::client(None).unwrap();
        assert_eq!(text(&http, &url, 10).await, Err(LookupError("the answer is too long".into())));
    }

    // Guards against an error answer shown as an address, and the fallback's raw codes shown as names.
    #[test]
    fn answers_are_read() {
        let refused = serde_json::json!({"success": false, "ip": "192.0.2.1"});
        assert!(read_who(&refused).is_none());
        let info = read_fallback(&serde_json::json!({
            "ip": "192.0.2.1", "city": "Riga", "country": "LV", "org": "AS64500 Example Telecom SIA"
        }))
        .unwrap();
        assert_eq!(info.provider.as_deref(), Some("Example Telecom SIA"));
        assert_eq!(info.flag.as_deref(), Some("🇱🇻"));
        let plain = read_fallback(&serde_json::json!({"ip": "192.0.2.1", "org": "ASTER Telecom"})).unwrap();
        assert_eq!(plain.provider.as_deref(), Some("ASTER Telecom"));
    }
}
