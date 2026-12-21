//! The list of the rule changes editor: a profile's rules with the user's own changes in place, as the
//! core gets them (`noctur_core::config::rules::apply`), and the changes it saves back.

use noctur_core::yaml::{Map, Node};

/// Where a rule comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Profile,
    /// The user's, added at the start (`prepend`).
    First,
    /// The user's, added at the end (`append`).
    Last,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The rule without its place: `DOMAIN,example.com,DIRECT`.
    pub rule: String,
    /// For the user's rules written as `3,DOMAIN,...`: that far from their end.
    pub offset: Option<usize>,
    pub place: Place,
    /// A profile's rule taken out, or one of the user's that is not saved.
    pub deleted: bool,
    /// For the user's rules, where they stand in their list in the file. Kept, since a rule with an
    /// offset lands by the rules that came before it.
    pub order: i64,
}

impl Item {
    pub fn custom(&self) -> bool {
        self.place != Place::Profile
    }
}

/// The rules of a list in the YAML, the ones that are text.
fn strings(node: Option<&Node>) -> Vec<String> {
    node.and_then(Node::as_seq)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_scalar().map(|scalar| scalar.text.trim().to_owned()))
                .filter(|text| !text.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Splits `offset,rule`, as the core's side does: a number followed by a single part is a rule.
fn placed(rule: &str) -> (Option<usize>, &str) {
    if let Some((offset, rest)) = rule.split_once(',')
        && let Ok(offset) = offset.trim().parse::<i64>()
        && rest.contains(',')
    {
        return (Some(usize::try_from(offset).unwrap_or(0)), rest);
    }
    (None, rule)
}

/// A profile's rules from its YAML.
pub fn profile_rules(profile: &Map) -> Vec<String> {
    strings(profile.get("rules"))
}

/// The names a rule can send to: the profile's groups and servers, then the core's own.
pub fn targets(profile: &Map) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for key in ["proxy-groups", "proxies"] {
        for entry in profile.get(key).and_then(Node::as_seq).into_iter().flatten() {
            if let Some(name) = entry.as_map().and_then(|entry| entry.str("name"))
                && !names.iter().any(|known| known == name)
            {
                names.push(name.to_owned());
            }
        }
    }
    for name in ["DIRECT", "REJECT", "REJECT-DROP", "PASS", "COMPATIBLE"] {
        if !names.iter().any(|known| known == name) {
            names.push(name.into());
        }
    }
    names
}

/// The rules in the order the core gets them, the deleted ones marked.
pub fn load(profile: &[String], changes: &Map) -> Vec<Item> {
    let item = |rule: &str, offset, place, order| Item {
        rule: rule.to_owned(),
        offset,
        place,
        deleted: false,
        order,
    };
    let mut rules: Vec<Item> = profile.iter().map(|rule| item(rule, None, Place::Profile, 0)).collect();

    let mut first = Vec::new();
    for (order, text) in (0..).zip(strings(changes.get("prepend"))) {
        match placed(&text) {
            (Some(offset), rule) => {
                rules.insert(offset.min(rules.len()), item(rule, Some(offset), Place::First, order));
            }
            (None, rule) => first.push(item(rule, None, Place::First, order)),
        }
    }
    first.append(&mut rules);
    let mut rules = first;

    let mut last = Vec::new();
    for (order, text) in (0..).zip(strings(changes.get("append"))) {
        match placed(&text) {
            (Some(offset), rule) => {
                let at = rules.len() - offset.min(rules.len());
                rules.insert(at, item(rule, Some(offset), Place::Last, order));
            }
            (None, rule) => last.push(item(rule, None, Place::Last, order)),
        }
    }
    rules.append(&mut last);

    let deleted = strings(changes.get("delete"));
    for rule in rules.iter_mut().filter(|rule| rule.place == Place::Profile) {
        rule.deleted = deleted.contains(&rule.rule);
    }
    rules
}

/// The changes to save: the user's rules that stay, and the profile's that are taken out.
pub fn save(items: &[Item]) -> String {
    let list = |place: Place| -> Node {
        let mut kept: Vec<&Item> = items.iter().filter(|item| item.place == place && !item.deleted).collect();
        kept.sort_by_key(|item| item.order);
        Node::Seq(
            kept.into_iter()
                .map(|item| match item.offset {
                    Some(offset) => Node::from(format!("{offset},{}", item.rule)),
                    None => Node::from(item.rule.as_str()),
                })
                .collect(),
        )
    };
    let mut changes = Map::new();
    changes.set("prepend", list(Place::First));
    changes.set("append", list(Place::Last));
    changes.set(
        "delete",
        Node::Seq(
            items
                .iter()
                .filter(|item| item.place == Place::Profile && item.deleted)
                .map(|item| Node::from(item.rule.as_str()))
                .collect(),
        ),
    );
    changes.to_yaml()
}

/// Adds the user's rule at the start of the list, or at its end, and first or last in the file. At the end
/// it goes before a closing MATCH, which takes everything, so that the core can reach it: written as
/// `1,RULE`, one place from the end.
pub fn add(items: &mut Vec<Item>, rule: String, first: bool) {
    let place = if first { Place::First } else { Place::Last };
    let orders = items.iter().filter(|item| item.place == place).map(|item| item.order);
    let order = if first { orders.min().unwrap_or(0) - 1 } else { orders.max().unwrap_or(0) + 1 };
    let mut item = Item { rule, offset: None, place, deleted: false, order };
    if first {
        items.insert(0, item);
        return;
    }
    let last = items.iter().rposition(|item| !item.deleted);
    match last.filter(|at| parts(&items[*at].rule).0 == "MATCH") {
        Some(at) => {
            item.offset = Some(1);
            items.insert(at, item);
        }
        None => items.push(item),
    }
}

/// A rule's type, what it matches, and where it sends, split at the commas outside brackets.
pub fn parts(rule: &str) -> (String, String, String) {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    for (at, c) in rule.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(rule[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(rule[start..].trim());
    let kind = parts.first().copied().unwrap_or_default().to_owned();
    if kind == "MATCH" {
        return (kind, String::new(), parts.get(1).copied().unwrap_or_default().to_owned());
    }
    let payload = parts.get(1).copied().unwrap_or_default().to_owned();
    let target = parts.get(2..).map(|rest| rest.join(",")).unwrap_or_default();
    (kind, payload, target)
}

/// A rule type of mihomo, as 1.5's editor offers them.
pub struct Type {
    pub name: &'static str,
    pub example: &'static str,
    /// Takes `no-resolve` and `src`.
    pub options: bool,
    pub valid: fn(&str) -> bool,
}

fn any(_: &str) -> bool {
    true
}

fn domain(value: &str) -> bool {
    let label = |part: &str| {
        !part.is_empty()
            && part.len() <= 63
            && !part.starts_with('-')
            && !part.ends_with('-')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let parts: Vec<&str> = value.split('.').collect();
    let top = parts.last().copied().unwrap_or_default();
    (value.len() <= 253
        && parts.len() >= 2
        && parts.iter().all(|part| label(part))
        && top.len() >= 2
        && top.chars().all(|c| c.is_ascii_alphabetic()))
        || ["localhost", "local", "localdomain"].contains(&value.to_lowercase().as_str())
}

fn suffix(value: &str) -> bool {
    value != "localhost" && value != "local" && value != "localdomain" && domain(value)
}

fn keyword(value: &str) -> bool {
    !value.is_empty() && !value.contains(',') && !value.contains(' ')
}

fn pattern(value: &str) -> bool {
    regex::Regex::new(value).is_ok()
}

fn number(value: &str) -> bool {
    value.parse::<f64>().is_ok_and(|number| number != 0.0)
}

fn port(value: &str) -> bool {
    !value.starts_with('0') && value.parse::<u16>().is_ok_and(|port| port > 0)
}

fn network(value: &str) -> bool {
    value == "tcp" || value == "udp"
}

fn cidr(value: &str) -> bool {
    let Some((address, written)) = value.split_once('/') else { return false };
    let Ok(bits) = written.parse::<u8>() else { return false };
    if written.len() > 1 && written.starts_with('0') {
        return false;
    }
    match address.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(_)) => {
            bits <= 32 && !address.split('.').any(|part| part.len() > 1 && part.starts_with('0'))
        }
        Ok(std::net::IpAddr::V6(_)) => bits <= 128,
        Err(_) => false,
    }
}

/// The number of `(...)` clauses at the top of a logical rule's payload.
fn clauses(value: &str) -> usize {
    let inner = value.trim().strip_prefix('(').and_then(|value| value.strip_suffix(')')).unwrap_or_default();
    let (mut depth, mut count) = (0i32, 0);
    for c in inner.chars() {
        match c {
            '(' => {
                if depth == 0 {
                    count += 1;
                }
                depth += 1;
            }
            ')' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return 0;
        }
    }
    if depth == 0 { count } else { 0 }
}

fn two_clauses(value: &str) -> bool {
    clauses(value) >= 2
}

fn one_clause(value: &str) -> bool {
    clauses(value) >= 1
}

pub const TYPES: &[Type] = &[
    Type { name: "DOMAIN", example: "example.com", options: false, valid: domain },
    Type { name: "DOMAIN-SUFFIX", example: "example.com", options: false, valid: suffix },
    Type { name: "DOMAIN-KEYWORD", example: "example", options: false, valid: keyword },
    Type { name: "DOMAIN-REGEX", example: "example.*", options: false, valid: pattern },
    Type { name: "GEOSITE", example: "youtube", options: false, valid: any },
    Type { name: "GEOIP", example: "CN", options: true, valid: any },
    Type { name: "SRC-GEOIP", example: "CN", options: false, valid: any },
    Type { name: "IP-ASN", example: "13335", options: true, valid: number },
    Type { name: "SRC-IP-ASN", example: "9808", options: false, valid: number },
    Type { name: "IP-CIDR", example: "127.0.0.0/8", options: true, valid: cidr },
    Type { name: "IP-CIDR6", example: "2620:0:2d0:200::7/32", options: true, valid: cidr },
    Type { name: "SRC-IP-CIDR", example: "192.168.1.201/32", options: false, valid: cidr },
    Type { name: "IP-SUFFIX", example: "8.8.8.8/24", options: true, valid: cidr },
    Type { name: "SRC-IP-SUFFIX", example: "192.168.1.201/8", options: false, valid: cidr },
    Type { name: "SRC-PORT", example: "7777", options: false, valid: port },
    Type { name: "DST-PORT", example: "80", options: false, valid: port },
    Type { name: "IN-PORT", example: "7897", options: false, valid: port },
    Type { name: "DSCP", example: "4", options: false, valid: any },
    Type {
        name: "PROCESS-NAME",
        example: if cfg!(windows) { "chrome.exe" } else { "curl" },
        options: false,
        valid: any,
    },
    Type {
        name: "PROCESS-PATH",
        example: if cfg!(windows) {
            "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"
        } else {
            "/usr/bin/wget"
        },
        options: false,
        valid: any,
    },
    Type { name: "PROCESS-NAME-REGEX", example: ".*telegram.*", options: false, valid: any },
    Type {
        name: "PROCESS-PATH-REGEX",
        example: if cfg!(windows) { "(?i).*Application\\chrome.*" } else { ".*bin/wget" },
        options: false,
        valid: any,
    },
    Type { name: "NETWORK", example: "udp", options: false, valid: network },
    Type { name: "UID", example: "1001", options: false, valid: number },
    Type { name: "IN-TYPE", example: "SOCKS/HTTP", options: false, valid: any },
    Type { name: "IN-USER", example: "mihomo", options: false, valid: any },
    Type { name: "IN-NAME", example: "ss", options: false, valid: any },
    Type { name: "SUB-RULE", example: "(NETWORK,tcp)", options: false, valid: any },
    Type { name: "RULE-SET", example: "providername", options: true, valid: any },
    Type { name: "AND", example: "((DOMAIN,example.com),(NETWORK,UDP))", options: false, valid: two_clauses },
    Type { name: "OR", example: "((NETWORK,UDP),(DOMAIN,example.com))", options: false, valid: two_clauses },
    Type { name: "NOT", example: "((DOMAIN,example.com))", options: false, valid: one_clause },
    Type { name: "MATCH", example: "", options: false, valid: any },
];

pub fn rule_type(name: &str) -> &'static Type {
    TYPES.iter().find(|kind| kind.name == name).unwrap_or(&TYPES[0])
}

/// The rule the form makes, or None while its payload is missing or wrong.
pub fn compose(kind: &str, payload: &str, target: &str, no_resolve: bool, src: bool) -> Option<String> {
    let kind = rule_type(kind);
    let payload = payload.trim();
    let target = target.trim();
    if kind.name == "MATCH" {
        return Some(format!("MATCH,{target}"));
    }
    if payload.is_empty() || !(kind.valid)(payload) {
        return None;
    }
    let mut rule = format!("{},{payload},{target}", kind.name);
    if kind.options && no_resolve {
        rule.push_str(",no-resolve");
    }
    if kind.options && src {
        rule.push_str(",src");
    }
    Some(rule)
}

#[cfg(test)]
mod tests {
    use super::*;
    use noctur_core::yaml::parse_map;

    // Guards against a rule added at the end that the core never reaches: after a closing MATCH, which takes
    // everything.
    #[test]
    fn a_rule_added_at_the_end_comes_before_match() {
        let profile: Vec<String> = ["DOMAIN,a.com,DIRECT", "MATCH,Proxy"].map(String::from).into();
        let mut items = load(&profile, &parse_map("{}").unwrap());
        add(&mut items, "DOMAIN-KEYWORD,ads,REJECT".into(), false);
        let core = noctur_core::config::rules::apply(profile.clone(), &parse_map(&save(&items)).unwrap());
        assert_eq!(core, ["DOMAIN,a.com,DIRECT", "DOMAIN-KEYWORD,ads,REJECT", "MATCH,Proxy"]);
        let shown: Vec<&str> = items.iter().map(|item| item.rule.as_str()).collect();
        assert_eq!(shown, core);
    }

    // Guards against an editor that shows the rules in another order than the core uses them, or that
    // loses, moves or doubles the user's changes when it saves them back.
    #[test]
    fn the_list_is_the_cores_order_and_saves_the_changes_back() {
        let profile: Vec<String> =
            ["DOMAIN,a.com,DIRECT", "GEOIP,CN,DIRECT", "MATCH,Proxy"].map(String::from).into();
        let text = "prepend:\n  - DOMAIN,first.com,DIRECT\n  - 1,DOMAIN,second.com,DIRECT\nappend:\n  - DOMAIN,last.com,REJECT\n  - 1,DOMAIN,before-match.com,REJECT\ndelete:\n  - GEOIP,CN,DIRECT\n";
        let changes = parse_map(text).unwrap();
        let items = load(&profile, &changes);

        let core = noctur_core::config::rules::apply(profile.clone(), &changes);
        let shown: Vec<&str> =
            items.iter().filter(|item| !item.deleted).map(|item| item.rule.as_str()).collect();
        assert_eq!(shown, core);

        let saved = parse_map(&save(&items)).unwrap();
        for key in ["prepend", "append", "delete"] {
            assert_eq!(strings(saved.get(key)), strings(changes.get(key)), "{key}");
        }
    }
}
