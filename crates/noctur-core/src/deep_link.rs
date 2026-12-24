//! Links that open the app: `clash://install-config?url=...&name=...`, also with `mihomo` or `noctur`.

use url::{Host, Url};

pub const SCHEMES: [&str; 3] = ["clash", "mihomo", "noctur"];

/// The longest name DNS allows.
const LONGEST_HOST: usize = 253;
/// Characters of a subscription's name.
const LONGEST_NAME: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeepLink {
    /// Ask the user whether to add this subscription. The link can come from any web page, so nothing is
    /// added without a yes.
    AddSubscription { url: String, name: Option<String> },
}

impl DeepLink {
    /// None for a link that is not one of ours or has no web address in it.
    pub fn read(link: &str) -> Option<Self> {
        let link = Url::parse(link).ok()?;
        if !SCHEMES.contains(&link.scheme()) || link.host_str() != Some("install-config") {
            return None;
        }
        let value =
            |key: &str| link.query_pairs().find(|(k, _)| k == key).map(|(_, value)| value.into_owned());
        let url = value("url").filter(|url| crate::profile::is_web_link(url))?;
        // The question shows the whole server, and no longer name can be looked up.
        let host = Url::parse(&url).ok()?.host_str()?.len();
        if host > LONGEST_HOST {
            return None;
        }
        let name = value("name").map(|name| one_line(&name)).filter(|name| !name.is_empty());
        Some(DeepLink::AddSubscription { url, name })
    }

    /// The server of a web address, with its port when the address names one; the address itself when it
    /// cannot be read.
    pub fn server(url: &str) -> String {
        let Some(parsed) = Url::parse(url).ok().filter(|parsed| parsed.host_str().is_some()) else {
            return url.to_owned();
        };
        let host = parsed.host_str().unwrap_or_default();
        match parsed.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_owned(),
        }
    }

    /// Whether others on the network can read and change what this address answers: plain http, unless the
    /// server is this computer.
    pub fn is_unprotected(url: &str) -> bool {
        let Ok(url) = Url::parse(url) else { return false };
        let here = match url.host() {
            Some(Host::Domain(name)) => name == "localhost",
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        };
        url.scheme() == "http" && !here
    }

    /// The link among the arguments a program was started with.
    pub fn among(args: impl IntoIterator<Item = String>) -> Option<String> {
        args.into_iter()
            .find(|arg| arg.split_once("://").is_some_and(|(scheme, _)| SCHEMES.contains(&scheme)))
    }
}

/// A name from a link, safe to show beside other words: on one line, without characters that are not seen or
/// turn the direction of the text, and cut with "…" when it is very long.
fn one_line(name: &str) -> String {
    let hidden = |c: char| {
        matches!(
            c,
            '\u{ad}' | '\u{61c}' | '\u{200b}' | '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}'
        )
    };
    // Line breaks and tabs are white space; the other control characters go.
    let shown: String =
        name.chars().filter(|c| c.is_whitespace() || !(c.is_control() || hidden(*c))).collect();
    let line = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(LONGEST_NAME) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against panels' links that do nothing: with an address that is not encoded, a slash before the
    // query, or a name in Cyrillic; and against a link that makes the app read a local file.
    #[test]
    fn links_of_panels_are_understood() {
        let read =
            |link: &str| DeepLink::read(link).map(|DeepLink::AddSubscription { url, name }| (url, name));
        let sub = || "https://example.com/sub?token=a".to_owned();
        assert_eq!(
            read(
                "clash://install-config?url=https%3A%2F%2Fexample.com%2Fsub%3Ftoken%3Da&name=%D0%9C%D0%BE%D0%B9"
            ),
            Some((sub(), Some("Мой".into())))
        );
        assert_eq!(
            read("noctur://install-config/?url=https://example.com/sub?token=a&name="),
            Some((sub(), None))
        );
        assert_eq!(read("mihomo://install-config?url=file:///etc/passwd"), None);
        assert_eq!(read("clash://other?url=https://example.com"), None);
        assert_eq!(read("https://install-config?url=https://example.com"), None);
        let args = ["Noctur.exe", "--x", "clash://install-config?url=a"].map(String::from);
        assert_eq!(DeepLink::among(args).as_deref(), Some("clash://install-config?url=a"));
    }

    // Guards against a link whose name adds a line such as "Server: ..." to the question, turns the text
    // around, or fills the window; and against a name of several words or an emoji that is changed.
    #[test]
    fn a_name_stays_on_its_line() {
        let name = |name: &str| {
            let link = Url::parse_with_params(
                "clash://install-config",
                [("url", "https://example.com/sub"), ("name", name)],
            );
            let DeepLink::AddSubscription { name, .. } = DeepLink::read(link.unwrap().as_str()).unwrap();
            name
        };
        assert_eq!(
            name("Acme\r\nServer: a.example\u{2028}\u{85}x\u{0}").as_deref(),
            Some("Acme Server: a.example x")
        );
        assert_eq!(name("Ac\u{202e}me\u{200b}   \u{2066}VPN").as_deref(), Some("Acme VPN"));
        assert_eq!(name("\u{200b}\n"), None);
        assert_eq!(name(&"я".repeat(5000)), Some(format!("{}…", "я".repeat(100))));
        assert_eq!(name("Мой 👨‍💻 VPN").as_deref(), Some("Мой 👨‍💻 VPN"));
    }

    // Guards against a server's name that is longer than the window, so that its end is not seen.
    #[test]
    fn a_server_no_lookup_can_find_is_refused() {
        let link = |labels: usize| {
            format!("clash://install-config?url=https://{}example.com/sub", "a234567.".repeat(labels))
        };
        assert!(DeepLink::read(&link(30)).is_some());
        assert!(DeepLink::read(&link(31)).is_none());
    }

    // Guards against a question that says nothing of an address anyone on the way can read and change.
    #[test]
    fn plain_http_is_told_apart() {
        assert!(DeepLink::is_unprotected("HTTP://panel.example.com/sub"));
        assert!(DeepLink::is_unprotected("http://127.0.0.1.example.com/sub"));
        assert!(!DeepLink::is_unprotected("https://panel.example.com/sub"));
        assert!(!DeepLink::is_unprotected("http://127.0.0.1:3001/sub"));
        assert!(!DeepLink::is_unprotected("http://[::1]:3001/sub"));
    }
}
