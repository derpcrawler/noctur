//! The groups Home and Proxy Groups show, with their members.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::client::{ApiError, CoreApi};
use super::types::{DelayResult, Proxy};
use crate::cache::{DelayCache, milliseconds};
use crate::settings::core::Mode;
use crate::yaml::{Map, Node};

const GLOBAL: &str = "GLOBAL";
const LOAD_BALANCE: &str = "LoadBalance";

/// Above this many providers, one request for all of them is cheaper than one for each.
const SINGLE_PROVIDER_REQUESTS: usize = 8;
/// The members of all groups together, 32 bytes each. A subscription can put all its servers into every
/// group with one line, so their number is the product of the two; groups past this have fewer or none.
const MAX_MEMBERS: usize = 1_000_000;

/// A server or group is kept once, however many groups it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub proxy: Arc<Proxy>,
    /// The address the profile tests this group with.
    pub test_url: Option<String>,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub proxy: Arc<Proxy>,
    /// The `serverDescription` of the profile.
    pub description: Option<Arc<str>>,
    /// For a member that is a group: the server its route ends on. Such a group is often hidden, so this
    /// is the only place the server appears.
    pub route_end: Option<Arc<Proxy>>,
    /// For a member whose route ends on a load-balance group, which has no single server: the average of
    /// that group's members.
    pub balanced: Option<DelayResult>,
}

impl Member {
    /// The delay to show: None without a result, 0 for a failed test.
    ///
    /// A group has two results, its own and that of the server or load-balance group its route ends on, and
    /// the newer one counts. The core drops all results when it reloads its config; the servers' come back
    /// from the cache, a group's own does not until the group is tested by name again.
    pub fn delay(&self) -> Option<u32> {
        let end = self.balanced.as_ref().or_else(|| self.route_end.as_ref()?.history.last());
        newer(self.proxy.history.last(), end).map(|result| result.delay)
    }

    /// True for the direct connection and for a group that ends on it. Its delay says nothing about a
    /// proxy.
    pub fn is_direct(&self) -> bool {
        let end = if self.proxy.is_group() { self.route_end.as_ref() } else { Some(&self.proxy) };
        end.is_some_and(|proxy| proxy.kind == "Direct")
    }
}

/// The visible groups in the profile's order, GLOBAL first in global mode. `config` is the config the
/// core runs with.
pub async fn groups(
    api: &CoreApi,
    mode: Mode,
    config: &Map,
    delays: &DelayCache,
) -> Result<Vec<Group>, ApiError> {
    if mode == Mode::Direct {
        return Ok(Vec::new());
    }
    let mut proxies = api.proxies().await?.proxies;
    delays.fill(proxies.values_mut());
    let proxies = shared(proxies);

    let declared: Vec<&Map> = maps(config, "proxy-groups").collect();
    let url_of = |group: Option<&Map>| group.and_then(|g| g.str("url")).map(str::to_owned);
    let mut shown: Vec<Shown> = Vec::new();
    if mode == Mode::Global
        && let Some(global) = proxies.get(GLOBAL).filter(|p| p.is_group() && !p.hidden)
    {
        let url = url_of(declared.iter().find(|g| g.str("name") == Some(GLOBAL)).copied());
        shown.push((global.clone(), url.or_else(|| global.test_url.clone()), Vec::new()));
    }
    for group in &declared {
        let Some(name) = group.str("name").filter(|name| *name != GLOBAL) else { continue };
        if let Some(proxy) = proxies.get(name).filter(|p| p.is_group() && !p.hidden) {
            let providers = group.get("use").and_then(crate::settings::app::strings).unwrap_or_default();
            shown.push((proxy.clone(), url_of(Some(group)), providers));
        }
    }

    let mut from_providers = provider_proxies(api, &shown, &proxies).await;
    delays.fill(from_providers.values_mut());
    let from_providers = shared(from_providers);
    let find = |name: &str| proxies.get(name).or_else(|| from_providers.get(name));

    let descriptions: HashMap<&str, Arc<str>> = maps(config, "proxies")
        .filter_map(|proxy| Some((proxy.str("name")?, proxy.str("serverDescription")?.into())))
        .collect();
    Ok(with_members(&shown, find, &descriptions))
}

/// A group to show, with its test address and the providers it uses.
type Shown = (Arc<Proxy>, Option<String>, Vec<String>);

fn with_members<'a>(
    shown: &[Shown],
    find: impl Fn(&str) -> Option<&'a Arc<Proxy>> + Copy,
    descriptions: &HashMap<&str, Arc<str>>,
) -> Vec<Group> {
    let mut ends = HashMap::new();
    let mut averages = HashMap::new();
    let mut member = |name: &String| {
        let proxy = find(name)?;
        let (route_end, balanced) = ends.entry(proxy.name.as_str()).or_insert_with(|| {
            let end = if proxy.is_group() { route_end(proxy, find) } else { None };
            match end {
                Some(end) if end.is_group() => {
                    (None, averages.entry(end.name.as_str()).or_insert_with(|| average(end, find)).clone())
                }
                end => (end.cloned(), None),
            }
        });
        Some(Member {
            description: descriptions.get(proxy.name.as_str()).cloned(),
            route_end: route_end.clone(),
            balanced: balanced.clone(),
            proxy: proxy.clone(),
        })
    };
    let mut left = MAX_MEMBERS;
    let group = |(proxy, test_url, _): &Shown| {
        let members: Vec<_> = proxy.all.iter().flatten().filter_map(&mut member).take(left).collect();
        left -= members.len();
        Group { proxy: proxy.clone(), test_url: test_url.clone(), members }
    };
    shown.iter().map(group).collect()
}

fn shared(proxies: HashMap<String, Proxy>) -> HashMap<String, Arc<Proxy>> {
    proxies.into_iter().map(|(name, proxy)| (name, Arc::new(proxy))).collect()
}

fn maps<'a>(config: &'a Map, key: &str) -> impl Iterator<Item = &'a Map> {
    config.get(key).and_then(Node::as_seq).into_iter().flatten().filter_map(Node::as_map)
}

/// Servers of providers, which the core does not list with the others.
async fn provider_proxies(
    api: &CoreApi,
    shown: &[Shown],
    known: &HashMap<String, Arc<Proxy>>,
) -> HashMap<String, Proxy> {
    let mut missing = HashSet::new();
    let mut providers = HashSet::new();
    let mut ask_all = false;
    for (group, _, used) in shown {
        for name in group.all.iter().flatten().filter(|name| !known.contains_key(*name)) {
            missing.insert(name.as_str());
            providers.extend(used.iter().map(String::as_str));
            ask_all |= used.is_empty();
        }
    }
    if missing.is_empty() {
        return HashMap::new();
    }
    let answers = if ask_all || providers.len() > SINGLE_PROVIDER_REQUESTS {
        api.proxy_providers().await.map(|all| all.into_values().collect::<Vec<_>>())
    } else {
        futures_util::future::try_join_all(providers.into_iter().map(|name| api.proxy_provider(name))).await
    };
    let found = answers.unwrap_or_default().into_iter().flat_map(|provider| provider.proxies);
    found.filter(|proxy| missing.contains(proxy.name.as_str())).map(|p| (p.name.clone(), p)).collect()
}

/// Follows the selections from a group through nested groups to a server, or to a load-balance group, which
/// selects none. None when a selection is not known or the groups select each other in a circle.
fn route_end<'a>(
    group: &'a Arc<Proxy>,
    find: impl Fn(&str) -> Option<&'a Arc<Proxy>>,
) -> Option<&'a Arc<Proxy>> {
    let mut seen = HashSet::new();
    let mut at = group;
    while at.is_group() && at.kind != LOAD_BALANCE {
        if !seen.insert(at.name.as_str()) {
            return None;
        }
        at = find(&at.now)?;
    }
    Some(at)
}

/// The delay of a load-balance group: a connection goes through any member that works, so it is their
/// average, and 0 when all of them failed. The direct connection and members without a result do not count.
fn average<'a>(
    group: &'a Proxy,
    find: impl Fn(&str) -> Option<&'a Arc<Proxy>> + Copy,
) -> Option<DelayResult> {
    let results: Vec<_> = group
        .all
        .iter()
        .flatten()
        .filter_map(|name| {
            let member = find(name)?;
            let end = route_end(member, find).filter(|end| end.kind != "Direct")?;
            newer(member.history.last(), end.history.last())
        })
        .collect();
    let newest = results.iter().copied().reduce(|a, b| newer(Some(a), Some(b)).unwrap_or(a))?;
    let working: Vec<_> = results.iter().map(|result| u64::from(result.delay)).filter(|ms| *ms > 0).collect();
    let delay = working.iter().sum::<u64>().checked_div(working.len() as u64).unwrap_or(0);
    Some(DelayResult { time: newest.time.clone(), delay: delay as u32 })
}

/// The newer of two results, the first when they are of the same time.
fn newer<'a>(a: Option<&'a DelayResult>, b: Option<&'a DelayResult>) -> Option<&'a DelayResult> {
    let at = |result: &DelayResult| milliseconds(&result.time).unwrap_or(0);
    match (a, b) {
        (Some(a), Some(b)) if at(b) > at(a) => Some(b),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
mod tests {
    use super::super::types::DelayResult;
    use super::*;

    fn server(name: &str, kind: &str, time: &str, delay: u32) -> Proxy {
        let history = vec![DelayResult { time: time.into(), delay }];
        Proxy { name: name.into(), kind: kind.into(), history, ..Default::default() }
    }

    fn group(name: &str, now: &str) -> Proxy {
        Proxy { name: name.into(), now: now.into(), all: Some(vec![now.into()]), ..Default::default() }
    }

    // Guards against the app freezing on groups that select each other.
    #[test]
    fn a_route_ends_on_a_server_or_nowhere() {
        let table = [
            group("Outer", "Inner"),
            group("Inner", "Paris"),
            server("Paris", "Vless", "", 1),
            group("A", "B"),
            group("B", "A"),
            group("Lost", "Gone"),
        ]
        .map(Arc::new);
        let find = |name: &str| table.iter().find(|p| p.name == name);
        assert_eq!(route_end(&table[0], find).unwrap().name, "Paris");
        assert!(route_end(&table[3], find).is_none());
        assert!(route_end(&table[5], find).is_none());
    }

    // Guards against a few hundred kilobytes of groups that each hold every server filling the memory: a
    // server is there once, and the members of all groups have a limit.
    #[test]
    fn many_groups_with_many_servers_stay_small() {
        let paris = Arc::new(server("Paris", "Vless", "", 1));
        let big = Proxy { all: Some(vec!["Paris".into(); 10_000]), ..group("G", "Paris") };
        let shown = vec![(Arc::new(big), None, Vec::new()); 101];
        let groups = with_members(&shown, |_| Some(&paris), &HashMap::new());
        assert_eq!(groups[99].members.len(), 10_000);
        assert!(groups[100].members.is_empty());
        assert!(Arc::ptr_eq(&groups[0].members[0].proxy, &groups[99].members[0].proxy));
    }

    // Guards against a member group showing no delay after a reload, or an old one next to a newer, and
    // against the direct connection's delay shown as a proxy's.
    #[test]
    fn a_member_group_shows_the_newer_result() {
        let (ten, later) = ("2026-01-01T10:00:00Z", "2026-01-01T10:05:00Z");
        let member = |own: Option<(&str, u32)>, end: Option<Proxy>| {
            let mut proxy = group("G", "S");
            proxy.history =
                own.map(|(time, delay)| DelayResult { time: time.into(), delay }).into_iter().collect();
            Member { proxy: proxy.into(), description: None, route_end: end.map(Arc::new), balanced: None }
        };
        let end = |time: &str| Some(server("S", "Vless", time, 52));
        assert_eq!(member(None, end(ten)).delay(), Some(52));
        assert_eq!(member(Some((later, 61)), end(ten)).delay(), Some(61));
        assert_eq!(member(Some((ten, 61)), end(later)).delay(), Some(52));
        assert_eq!(member(None, None).delay(), None);
        assert!(member(None, Some(server("DIRECT", "Direct", ten, 5))).is_direct());
        assert!(!member(None, end(ten)).is_direct());
    }
}
