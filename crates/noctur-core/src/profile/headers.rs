//! What a subscription says about itself in the headers of its answer.

use base64::Engine;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use reqwest::header::HeaderMap;
use url::Url;

use super::{ProfileItem, UserInfo, usage_number};

/// The header `name`, or else one that ends with it, with a prefix such as `x-`, as 1.5 reads them. The
/// exact name wins, so that `x-upstream-content-type` cannot stand in for `content-type`.
fn find<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a [u8]> {
    let value = headers
        .get(name)
        .or_else(|| headers.iter().find(|(key, _)| key.as_str().ends_with(name)).map(|(_, value)| value));
    value.map(|value| value.as_bytes())
}

/// A header that holds text for people: `base64:` and the text in base64, or the text itself. Bytes that
/// are not UTF-8 are read as Latin-1.
fn text(headers: &HeaderMap, name: &str) -> Option<String> {
    Some(decode_text(find(headers, name)?))
}

fn decode_text(value: &[u8]) -> String {
    if let Some(encoded) = value.strip_prefix(b"base64:") {
        // Panels leave out the padding or use the alphabet for links.
        let lenient = GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent);
        let standard = GeneralPurpose::new(&base64::alphabet::STANDARD, lenient);
        let for_links = GeneralPurpose::new(&base64::alphabet::URL_SAFE, lenient);
        let encoded = encoded.trim_ascii();
        if let Ok(bytes) = standard.decode(encoded).or_else(|_| for_links.decode(encoded)) {
            return String::from_utf8_lossy(&bytes).into_owned();
        }
    }
    match std::str::from_utf8(value) {
        Ok(text) => text.to_owned(),
        Err(_) => value.iter().map(|byte| char::from(*byte)).collect(),
    }
}

/// A link of a subscription that may be opened. Only web links are accepted, so a file: link or one that
/// starts another app never reaches the system.
fn link(headers: &HeaderMap, name: &str) -> Option<String> {
    let value = std::str::from_utf8(find(headers, name)?).ok()?.trim();
    is_web_link(value).then(|| value.to_owned())
}

pub fn is_web_link(text: &str) -> bool {
    Url::parse(text).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

/// True unless the value is "false"; None without the header.
fn flag(headers: &HeaderMap, name: &str) -> Option<bool> {
    find(headers, name).map(|value| !value.trim_ascii().eq_ignore_ascii_case(b"false"))
}

/// The panel refuses this device because the subscription has its full number of devices.
pub fn device_limit_reached(headers: &HeaderMap) -> bool {
    ["x-hwid-limit", "x-hwid-max-devices-reached"]
        .iter()
        .any(|name| find(headers, name).is_some_and(|value| value.trim_ascii() == b"true"))
}

pub fn support_link(headers: &HeaderMap) -> Option<String> {
    link(headers, "support-url")
}

pub fn logo_link(headers: &HeaderMap) -> Option<String> {
    link(headers, "profile-logo")
}

pub fn is_web_page(headers: &HeaderMap) -> bool {
    let kind = find(headers, "content-type").map(|v| String::from_utf8_lossy(v).to_ascii_lowercase());
    kind.is_some_and(|kind| kind.contains("text/html") || kind.contains("text/xml"))
}

/// Takes over what the headers say. What they no longer say goes away.
pub fn apply(headers: &HeaderMap, item: &mut ProfileItem, named: bool) {
    if let Some(title) = text(headers, "profile-title") {
        item.name = title;
    } else if !named && let Some(name) = find(headers, "content-disposition").and_then(file_name) {
        item.name = name;
    }
    item.home = link(headers, "profile-web-page-url");
    item.home_name = text(headers, "profile-web-page-name");
    item.support_url = support_link(headers);
    item.announce = text(headers, "announce").map(|text| text.replace("\\n", "\n"));
    item.user_info = find(headers, "subscription-userinfo").map(user_info);
    item.global_mode = flag(headers, "global-mode");
    item.expand_proxy_groups = flag(headers, "expand-proxy-groups");
    let interval = find(headers, "profile-update-interval").and_then(update_minutes);
    item.locked = interval.is_some();
    if let Some(minutes) = interval {
        item.interval = minutes;
    }
}

/// `profile-update-interval` is in whole hours, up to a year. Anything else is ignored: the profile would
/// be due at every check, or never.
fn update_minutes(value: &[u8]) -> Option<i64> {
    let text = std::str::from_utf8(value).ok()?.trim();
    let digits = text.bytes().all(|b| b.is_ascii_digit());
    let hours: i64 = digits.then(|| text.parse().ok())??;
    (1..=8760).contains(&hours).then_some(hours * 60)
}

/// `upload=1234; download=2234; total=1024000; expire=2218532293`
fn user_info(value: &[u8]) -> UserInfo {
    let mut info = UserInfo::default();
    for part in String::from_utf8_lossy(value).split(';') {
        let Some((key, number)) = part.split_once('=') else { continue };
        // Some panels send fractions.
        let number =
            number.trim().parse::<f64>().ok().filter(|n| n.is_finite()).and_then(|n| usage_number(n as i64));
        match key.trim() {
            "upload" => info.upload = number,
            "download" => info.download = number,
            "total" => info.total = number,
            "expire" => info.expire = number,
            _ => {}
        }
    }
    info
}

/// The name in `attachment; filename="a.yaml"; filename*=UTF-8''a.yaml`. The second form wins.
fn file_name(value: &[u8]) -> Option<String> {
    let value = decode_text(value);
    let part = |key: &str| {
        value
            .split(';')
            .find_map(|part| part.trim().strip_prefix(key))
            .map(|name| name.trim().trim_matches('"'))
    };
    let name = match part("filename*=").and_then(|encoded| encoded.split_once("''")) {
        Some((_, encoded)) => percent_encoding::percent_decode_str(encoded).decode_utf8_lossy().into_owned(),
        None => part("filename=")?.to_owned(),
    };
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderName, HeaderValue};

    fn read(headers: &[(&str, &[u8])]) -> ProfileItem {
        let mut map = HeaderMap::new();
        for (name, value) in headers {
            map.insert(HeaderName::try_from(*name).unwrap(), HeaderValue::from_bytes(value).unwrap());
        }
        let mut item = ProfileItem { interval: 60, locked: true, ..Default::default() };
        apply(&map, &mut item, false);
        item
    }

    // Guards against garbled names: Cyrillic as plain bytes, and base64 without its padding.
    #[test]
    fn names_are_readable() {
        assert_eq!(read(&[("profile-title", "Мой VPN".as_bytes())]).name, "Мой VPN");
        assert_eq!(read(&[("x-profile-title", b"base64:0JzQvtC5IFZQTg")]).name, "Мой VPN");
        assert_eq!(read(&[("profile-title", b"caf\xe9")]).name, "café");
        assert_eq!(read(&[("announce", br"one\ntwo")]).announce.unwrap(), "one\ntwo");
        let file = b"attachment; filename=\"x.yaml\"; filename*=UTF-8''%D0%9C.yaml";
        assert_eq!(read(&[("content-disposition", file)]).name, "М.yaml");
        assert_eq!(read(&[("content-disposition", b"attachment;filename=\"my sub\"")]).name, "my sub");
    }

    // Guards against a subscription that opens something else than a web page, or sets an update time that
    // asks its server every minute or never.
    #[test]
    fn odd_values_are_ignored() {
        let item =
            read(&[("support-url", b"file:///etc/passwd"), ("profile-web-page-url", b"tg://resolve?x")]);
        assert_eq!((item.support_url, item.home), (None, None));
        for odd in ["0", "-1", "1.5", "8761", "12h", ""] {
            let item = read(&[("profile-update-interval", odd.as_bytes())]);
            assert_eq!((item.interval, item.locked), (60, false), "{odd:?}");
        }
        let item = read(&[("profile-update-interval", b" 12 ")]);
        assert_eq!((item.interval, item.locked), (720, true));
    }

    // Guards against a header with a longer name standing in for the one asked for, when the answer has
    // both: a proxy's x-upstream-content-type made a subscription read as a web page.
    #[test]
    fn the_exact_header_wins() {
        let mut map = HeaderMap::new();
        map.insert("x-upstream-content-type", HeaderValue::from_static("text/html"));
        map.insert("content-type", HeaderValue::from_static("text/yaml"));
        assert!(!is_web_page(&map));
        let item = read(&[("x-profile-title", b"Prefixed")]);
        assert_eq!(item.name, "Prefixed");
    }

    // Guards against usage numbers no plan can have: a negative one showed more than 100 % used, and one
    // near the end of i64 overflowed the sum of upload and download.
    #[test]
    fn impossible_usage_is_ignored() {
        let item =
            read(&[("subscription-userinfo", b"upload=-5e9; download=9.2e18; total=1e12; expire=-1e20")]);
        let info = item.user_info.unwrap();
        assert_eq!(
            (info.upload, info.download, info.total, info.expire),
            (None, None, Some(1_000_000_000_000), None)
        );
    }
}
