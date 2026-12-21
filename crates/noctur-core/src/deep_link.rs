//! Links that open the app: `clash://install-config?url=...&name=...`, also with `mihomo` or `noctur`.

use url::Url;

pub const SCHEMES: [&str; 3] = ["clash", "mihomo", "noctur"];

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
        Some(DeepLink::AddSubscription { url, name: value("name").filter(|name| !name.is_empty()) })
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

    /// The link among the arguments a program was started with.
    pub fn among(args: impl IntoIterator<Item = String>) -> Option<String> {
        args.into_iter()
            .find(|arg| arg.split_once("://").is_some_and(|(scheme, _)| SCHEMES.contains(&scheme)))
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
}
