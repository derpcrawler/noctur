//! The user's own changes to a profile's rules (`rules/<profile>.yaml`).

use std::collections::HashSet;

use crate::settings::app::strings;
use crate::yaml::Map;

/// Applies the changes. `prepend` and `append` add rules at the start and the end; a rule written as
/// `3,DOMAIN,example.com,DIRECT` goes three places from that end, counted with the deleted rules. `delete`
/// removes the profile's own rules by their text; the same rule added by the user stays, which moves it.
pub fn apply(rules: Vec<String>, changes: &Map) -> Vec<String> {
    let list = |key: &str| changes.get(key).and_then(strings).unwrap_or_default();
    let delete: HashSet<String> = list("delete").into_iter().collect();
    let mut rules: Vec<Option<String>> =
        rules.into_iter().map(|rule| (!delete.contains(&rule)).then_some(rule)).collect();

    let mut first = Vec::new();
    for rule in list("prepend") {
        match placed(&rule) {
            Some((offset, rule)) => rules.insert(offset.min(rules.len()), Some(rule.to_owned())),
            None => first.push(Some(rule)),
        }
    }
    first.append(&mut rules);
    let mut rules = first;

    let mut last = Vec::new();
    for rule in list("append") {
        match placed(&rule) {
            Some((offset, rule)) => {
                rules.insert(rules.len() - offset.min(rules.len()), Some(rule.to_owned()))
            }
            None => last.push(Some(rule)),
        }
    }
    rules.append(&mut last);
    rules.into_iter().flatten().collect()
}

/// Splits `offset,rule`. A number followed by a single part is an ordinary rule.
fn placed(rule: &str) -> Option<(usize, &str)> {
    let (offset, rest) = rule.split_once(',')?;
    let offset: i64 = offset.trim().parse().ok()?;
    rest.contains(',').then(|| (usize::try_from(offset).unwrap_or(0), rest))
}
