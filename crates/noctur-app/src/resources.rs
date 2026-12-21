//! Rules and the core's resources: the providers in 1.5's order, and where a provider's file lies.

use std::path::{Path, PathBuf};

use md5::{Digest, Md5};
use noctur_core::api::Rule;
use noctur_core::yaml::Map;

/// The two kinds of provider, by their key in the config.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Proxies,
    Rules,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Kind::Proxies => "proxy-providers",
            Kind::Rules => "rule-providers",
        }
    }

    /// The folder mihomo keeps a downloaded provider in, and the key of its content.
    fn folder(self) -> &'static str {
        match self {
            Kind::Proxies => "proxies",
            Kind::Rules => "rules",
        }
    }
}

/// Files first, then inline providers, then downloaded ones, as in 1.5.
pub fn source_order(source: &str) -> u8 {
    match source {
        "File" => 1,
        "Inline" => 2,
        "HTTP" => 3,
        _ => 4,
    }
}

/// What a provider's viewer shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A file to read, in the core's work folder or where the profile puts it.
    File(PathBuf),
    /// The servers or rules written in the profile itself, as YAML.
    Text(String),
}

/// Where the provider `name` keeps its servers or rules, from the config the core runs with.
pub fn source(config: &Map, work: &Path, kind: Kind, name: &str) -> Option<Source> {
    let provider = config.map(kind.key())?.map(name)?;
    if provider.str("type") == Some("inline") {
        let mut shown = Map::new();
        shown.set(kind.folder(), provider.get("payload")?.clone());
        return Some(Source::Text(shown.to_yaml()));
    }
    let path = match provider.str("path").filter(|path| !path.is_empty()) {
        Some(path) => PathBuf::from(path),
        // mihomo names a file it downloads without a path after the MD5 of the link.
        None => {
            let hash: String =
                Md5::digest(provider.str("url")?.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
            Path::new(kind.folder()).join(hash)
        }
    };
    Some(Source::File(if path.is_absolute() { path } else { work.join(path) }))
}

/// The rules with `filter` in their payload, type or target, case ignored.
pub fn filtered<'a>(rules: &'a [Rule], filter: &str) -> Vec<&'a Rule> {
    let filter = filter.to_lowercase();
    rules
        .iter()
        .filter(|rule| {
            filter.is_empty()
                || [&rule.payload, &rule.kind, &rule.proxy]
                    .iter()
                    .any(|field| field.to_lowercase().contains(&filter))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against the viewer opening the wrong file: a provider without a path is where mihomo
    // downloads it, under the MD5 of its link; a relative path is in the work folder; an inline
    // provider shows its own payload under its kind's key.
    #[test]
    fn a_provider_is_read_where_the_core_keeps_it() {
        let config = noctur_core::yaml::parse_map(
            "proxy-providers:\n  Main: {type: http, url: 'https://example.com/sub'}\n  Local: {type: file, path: ./local.yaml}\n\
             rule-providers:\n  ads: {type: inline, behavior: domain, payload: [example.com]}\n",
        )
        .unwrap();
        let work = Path::new("/work");
        assert_eq!(
            source(&config, work, Kind::Proxies, "Main"),
            Some(Source::File(work.join("proxies/3dd403f32a12bab6123243ae838133fb")))
        );
        assert_eq!(
            source(&config, work, Kind::Proxies, "Local"),
            Some(Source::File(work.join("./local.yaml")))
        );
        assert_eq!(
            source(&config, work, Kind::Rules, "ads"),
            Some(Source::Text("rules:\n  - example.com\n".into()))
        );
        assert_eq!(source(&config, work, Kind::Rules, "none"), None);
    }
}
