//! Profiles: the list in `profile.yaml` and the files in `profiles/`.

mod device;
mod headers;
mod store;
mod subscription;
pub(crate) mod updater;

pub use device::Device;
pub use headers::is_web_link;
pub use store::NewSubscription;
pub use subscription::capped;

use crate::settings::app::strings;
use crate::yaml::{Map, Node};

pub fn is_valid(map: &Map) -> bool {
    map.get("items").is_some_and(|items| items.as_seq().is_some())
}

/// Whether `id` names files in Noctur's own folders. The list of profiles is a file any program of the user can
/// write, and on Windows Noctur works as administrator with the paths made from its ids.
fn is_id(id: &str) -> bool {
    !id.starts_with('.')
        && !id.ends_with(['.', ' '])
        && !id.is_empty()
        && !id.contains(|c: char| c.is_control() || matches!(c, '/' | '\\' | ':'))
}

/// What the subscription reports about its traffic and end, from the `subscription-userinfo` header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UserInfo {
    pub upload: Option<i64>,
    pub download: Option<i64>,
    pub total: Option<i64>,
    /// Seconds since 1970.
    pub expire: Option<i64>,
}

/// The largest number of bytes or seconds a subscription's server is believed: about a thousand
/// petabytes, or a date some thirty billion years ahead. Sums of two such numbers stay within i64.
const MOST: i64 = 1 << 60;

/// A number of the subscription's usage as the server sent it, or None when no plan can have it: below
/// zero, or so large that adding or subtracting it overflows.
pub(crate) fn usage_number(n: i64) -> Option<i64> {
    (0..=MOST).contains(&n).then_some(n)
}

/// One profile of the list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProfileItem {
    pub id: String,
    pub name: String,
    /// A subscription has a link; a local profile has none.
    pub url: Option<String>,
    /// The user's own User-Agent for this subscription.
    pub user_agent: Option<String>,
    /// The User-Agent name that got a mihomo profile last time ("noctur", "mihomo", "clashMeta").
    pub agent: Option<String>,
    /// Whether the content is checked to be a mihomo config.
    pub verify: bool,
    pub auto_update: bool,
    /// Minutes between updates; 0 for never.
    pub interval: i64,
    /// The interval comes from the subscription, so the user cannot change it.
    pub locked: bool,
    /// Update through Noctur's own proxy port.
    pub use_proxy: bool,
    /// The last update, in milliseconds since 1970.
    pub updated: i64,
    pub home: Option<String>,
    pub home_name: Option<String>,
    pub support_url: Option<String>,
    pub announce: Option<String>,
    /// A link, or the image itself as a data: link.
    pub logo: Option<String>,
    pub user_info: Option<UserInfo>,
    /// False when the subscription forbids the global mode.
    pub global_mode: Option<bool>,
    pub expand_proxy_groups: Option<bool>,
    /// Keys this version does not know, kept as they are.
    other: Map,
}

impl ProfileItem {
    pub fn is_remote(&self) -> bool {
        self.url.is_some()
    }

    fn read(node: &Node) -> Option<Self> {
        let mut map = node.as_map()?.clone();
        let text = |map: &mut Map, key: &str| {
            map.remove(key)
                .filter(|node| !node.is_null())
                .and_then(|node| node.as_scalar().map(|s| s.text.clone()))
                .filter(|s| !s.is_empty())
        };
        let flag = |map: &mut Map, key: &str| map.remove(key).and_then(|node| node.as_bool());
        let number = |map: &mut Map, key: &str| map.remove(key).and_then(|node| node.as_i64());
        let id = text(&mut map, "id").filter(|id| is_id(id))?;
        let remote = text(&mut map, "type").as_deref() == Some("remote");
        Some(ProfileItem {
            name: text(&mut map, "name").unwrap_or_else(|| id.clone()),
            id,
            url: text(&mut map, "url").filter(|_| remote),
            user_agent: text(&mut map, "ua"),
            agent: text(&mut map, "agent"),
            verify: flag(&mut map, "verify").unwrap_or(true),
            auto_update: flag(&mut map, "autoUpdate").unwrap_or(true),
            interval: number(&mut map, "interval").unwrap_or(0).max(0),
            locked: flag(&mut map, "locked").unwrap_or(false),
            use_proxy: flag(&mut map, "useProxy").unwrap_or(false),
            updated: number(&mut map, "updated").unwrap_or(0),
            home: text(&mut map, "home"),
            home_name: text(&mut map, "homeName"),
            support_url: text(&mut map, "supportUrl"),
            announce: text(&mut map, "announce"),
            logo: text(&mut map, "logo"),
            user_info: map.remove("extra").and_then(|node| {
                let info = node.as_map()?;
                let number = |key| info.i64(key).and_then(usage_number);
                Some(UserInfo {
                    upload: number("upload"),
                    download: number("download"),
                    total: number("total"),
                    expire: number("expire"),
                })
            }),
            global_mode: flag(&mut map, "globalMode"),
            expand_proxy_groups: flag(&mut map, "expandProxyGroups"),
            other: map,
        })
    }

    fn write(&self) -> Map {
        let mut map = Map::new();
        map.set("id", self.id.as_str());
        map.set("name", self.name.as_str());
        map.set("type", if self.is_remote() { "remote" } else { "local" });
        let texts = [
            ("url", &self.url),
            ("ua", &self.user_agent),
            ("agent", &self.agent),
            ("home", &self.home),
            ("homeName", &self.home_name),
            ("supportUrl", &self.support_url),
            ("announce", &self.announce),
            ("logo", &self.logo),
        ];
        for (key, value) in texts {
            if let Some(value) = value {
                map.set(key, value.as_str());
            }
        }
        map.set("verify", self.verify);
        map.set("autoUpdate", self.auto_update);
        map.set("interval", self.interval);
        map.set("useProxy", self.use_proxy);
        map.set("updated", self.updated);
        if self.locked {
            map.set("locked", true);
        }
        if let Some(info) = self.user_info {
            let numbers = [
                ("upload", info.upload),
                ("download", info.download),
                ("total", info.total),
                ("expire", info.expire),
            ];
            map.set("extra", numbers.into_iter().filter_map(|(key, n)| Some((key, n?))).collect::<Map>());
        }
        let flags = [("globalMode", self.global_mode), ("expandProxyGroups", self.expand_proxy_groups)];
        for (key, value) in flags {
            if let Some(value) = value {
                map.set(key, value);
            }
        }
        for (key, value) in self.other.iter() {
            map.set(key, value.clone());
        }
        map
    }
}

/// The list of profiles and the one in use.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProfileList {
    pub current: Option<String>,
    pub items: Vec<ProfileItem>,
    other: Map,
}

impl ProfileList {
    pub fn read(map: &Map) -> Self {
        let mut other = map.clone();
        let current = other.remove("current").and_then(|node| strings(&Node::Seq(vec![node]))?.pop());
        let items = other.remove("items");
        let items = items.iter().flat_map(|n| n.as_seq()).flatten().filter_map(ProfileItem::read).collect();
        ProfileList { current: current.filter(|id| is_id(id) && id != "null"), items, other }
    }

    pub fn write(&self) -> Map {
        let mut map = self.other.clone();
        if let Some(current) = &self.current {
            map.set("current", current.as_str());
        }
        map.set("items", Node::Seq(self.items.iter().map(|item| Node::Map(item.write())).collect()));
        map
    }

    pub fn item(&self, id: &str) -> Option<&ProfileItem> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn current_item(&self) -> Option<&ProfileItem> {
        self.item(self.current.as_deref()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::parse_map;

    // Guards against a program without administrator rights choosing the folder in which Noctur and its core
    // write as administrator, through an id that leads out of Noctur's folders.
    #[test]
    fn an_id_stays_in_noctur_s_folders() {
        for id in
            ["../x", "/etc", r"C:\Program Files\Noctur\resources", r"..\x", "C:x", "..", ".", "x.", "x "]
        {
            let mut item = Map::new();
            item.set("id", id);
            let mut map = Map::new();
            map.set("current", id);
            map.set("items", Node::Seq(vec![Node::Map(item)]));
            let list = ProfileList::read(&map);
            assert!(list.current.is_none() && list.items.is_empty(), "{id}: {list:?}");
        }
    }

    // Guards against a list written by 1.5 losing profiles or fields, and against an id made only of
    // digits or like a number (1e5) no longer matching its file.
    #[test]
    fn the_list_of_1_5_survives_reading_and_writing() {
        let text = "
items:
  - id: \"19312345678\"
    name: \"2026\"
    type: remote
    url: https://example.com/sub
    verify: true
    autoUpdate: false
    interval: 720
    useProxy: false
    updated: 1797474991970
    agent: noctur
    extra: {upload: 1, download: 2, total: 0, expire: 2218532293}
    locked: true
    globalMode: false
    somethingNew: [1, {a: b}]
  - {id: \"1e5\", name: Local, type: local, verify: true, autoUpdate: true, interval: 0, useProxy: false, updated: 5}
current: \"1e5\"
later: 1
";
        let map = parse_map(text).unwrap();
        let list = ProfileList::read(&map);
        assert_eq!(list.current_item().unwrap().name, "Local");
        assert!(!list.current_item().unwrap().is_remote());
        assert_eq!(list.items[0].user_info.unwrap().expire, Some(2218532293));
        let written = parse_map(&list.write().to_yaml()).unwrap();
        assert_eq!(Node::Map(written).to_json(), Node::Map(map).to_json());
    }
}
