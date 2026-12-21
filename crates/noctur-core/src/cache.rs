//! Results that outlive the core and the app: the last delay of each server and the last address seen
//! behind each server.
//!
//! The core forgets its delays when it restarts or reloads its config, after sleep or a subscription
//! update, so without this the pages would be empty each time. Both caches are kept in files in the data
//! folder, in the format of 1.5. A change is written some seconds later, so a test of many servers is one
//! write.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::address::AddressInfo;
use crate::api::{DelayResult, Proxy};

/// How long after a change the file is written.
const SAVE_DELAY: Duration = Duration::from_secs(10);
/// Older results are not shown.
const MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_DELAYS: usize = 5000;
const MAX_ADDRESSES: usize = 50;

/// Milliseconds since 1970 for a time as the core writes it.
pub(crate) fn milliseconds(time: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(time).ok().map(|at| at.timestamp_millis())
}

pub(crate) fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[derive(Serialize, Deserialize)]
struct File<T> {
    version: u32,
    servers: HashMap<String, T>,
}

/// Entries by server name, the ones stored longest ago dropped first.
struct Recent<T> {
    entries: HashMap<String, (u64, T)>,
    stored: u64,
    limit: usize,
}

impl<T> Recent<T> {
    fn new(limit: usize) -> Self {
        Recent { entries: HashMap::new(), stored: 0, limit }
    }

    fn insert(&mut self, name: &str, value: T) {
        self.stored += 1;
        self.entries.insert(name.to_owned(), (self.stored, value));
        if self.entries.len() > self.limit {
            let oldest = self.entries.iter().min_by_key(|(_, (stored, _))| *stored);
            if let Some(name) = oldest.map(|(name, _)| name.clone()) {
                self.entries.remove(&name);
            }
        }
    }

    fn get(&self, name: &str) -> Option<&T> {
        self.entries.get(name).map(|(_, value)| value)
    }
}

/// A cache with its file.
struct Kept<T> {
    path: PathBuf,
    state: Mutex<State<T>>,
}

struct State<T> {
    recent: Recent<T>,
    /// A write is planned.
    due: bool,
}

impl<T: Clone + Serialize + for<'de> Deserialize<'de> + Send + 'static> Kept<T> {
    /// Reads the file. One that is missing or broken gives an empty cache. `at` is the time of an entry.
    fn open(path: PathBuf, limit: usize, at: fn(&T) -> Option<i64>) -> Arc<Self> {
        let mut recent = Recent::new(limit);
        let saved = std::fs::read_to_string(&path).ok();
        let saved = saved.and_then(|text| serde_json::from_str::<File<serde_json::Value>>(&text).ok());
        let mut entries: Vec<(i64, String, T)> = saved
            .into_iter()
            .flat_map(|file| file.servers)
            .filter_map(|(name, value)| {
                let value: T = serde_json::from_value(value).ok()?;
                Some((at(&value).filter(|at| now_ms() - at <= MAX_AGE_MS)?, name, value))
            })
            .collect();
        // Oldest first, so the limit drops the oldest.
        entries.sort_by_key(|(at, _, _)| *at);
        for (_, name, value) in entries {
            recent.insert(&name, value);
        }
        Arc::new(Kept { path, state: Mutex::new(State { recent, due: false }) })
    }

    fn state(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn store(self: &Arc<Self>, name: &str, value: T) {
        let mut state = self.state();
        state.recent.insert(name, value);
        if !std::mem::replace(&mut state.due, true) {
            let kept = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(SAVE_DELAY).await;
                kept.save_if_due();
            });
        }
    }

    fn save_if_due(&self) {
        let file = {
            let mut state = self.state();
            if !std::mem::take(&mut state.due) {
                return;
            }
            let entries = state.recent.entries.iter();
            File { version: 1, servers: entries.map(|(name, (_, v))| (name.clone(), v.clone())).collect() }
        };
        if let Ok(text) = serde_json::to_string(&file) {
            // After a failure the next change writes it again.
            let _ = crate::files::write_private(&self.path, &text);
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Delay {
    /// 0 for a failed test.
    delay: u32,
    time: String,
}

/// The last delay of each server.
#[derive(Clone)]
pub struct DelayCache(Arc<Kept<Delay>>);

impl DelayCache {
    pub fn open(path: &Path) -> Self {
        DelayCache(Kept::open(path.into(), MAX_DELAYS, |entry| milliseconds(&entry.time)))
    }

    /// Learns the last result of every server, and gives a server without one the result it had before.
    pub fn fill<'a>(&self, proxies: impl Iterator<Item = &'a mut Proxy>) {
        for proxy in proxies.filter(|proxy| !proxy.is_group()) {
            match proxy.history.last() {
                Some(last) => self.learn(&proxy.name, last.delay, last.time.clone()),
                None => {
                    let state = self.0.state();
                    let known = state.recent.get(&proxy.name);
                    let fresh =
                        known.filter(|k| milliseconds(&k.time).is_some_and(|at| now_ms() - at <= MAX_AGE_MS));
                    if let Some(known) = fresh {
                        proxy.history = vec![DelayResult { time: known.time.clone(), delay: known.delay }];
                    }
                }
            }
        }
    }

    /// Learns results of tests Noctur ran.
    pub fn remember<'a>(&self, results: impl IntoIterator<Item = (&'a str, u32)>) {
        let time = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        for (name, delay) in results {
            self.learn(name, delay, time.clone());
        }
    }

    fn learn(&self, name: &str, delay: u32, time: String) {
        let entry = Delay { delay, time };
        let known = self.0.state().recent.get(name) == Some(&entry);
        if !known && !name.is_empty() {
            self.0.store(name, entry);
        }
    }

    /// Writes the file now when a write is planned, before the app exits.
    pub fn save(&self) {
        self.0.save_if_due();
    }
}

/// An address with the time it was looked up, in milliseconds since 1970.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeenAddress {
    pub info: AddressInfo,
    pub at: i64,
}

/// The last "Proxy IP" of each server. "Your IP" is not kept: it changes with the network, and one from
/// another network would be wrong, not only old.
#[derive(Clone)]
pub struct AddressCache(Arc<Kept<SeenAddress>>);

impl AddressCache {
    pub fn open(path: &Path) -> Self {
        AddressCache(Kept::open(path.into(), MAX_ADDRESSES, |entry| Some(entry.at)))
    }

    pub fn remember(&self, server: &str, info: AddressInfo) {
        self.0.store(server, SeenAddress { info, at: now_ms() });
    }

    pub fn get(&self, server: &str) -> Option<SeenAddress> {
        self.0.state().recent.get(server).filter(|seen| now_ms() - seen.at <= MAX_AGE_MS).cloned()
    }

    pub fn save(&self) {
        self.0.save_if_due();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ago(hours: i64) -> String {
        (chrono::Utc::now() - chrono::Duration::hours(hours)).to_rfc3339()
    }

    fn server(history: Vec<DelayResult>) -> Proxy {
        Proxy { name: "Paris".into(), kind: "Vless".into(), history, ..Default::default() }
    }

    fn shown(cache: &DelayCache) -> Option<u32> {
        let mut proxy = server(vec![]);
        cache.fill(std::iter::once(&mut proxy));
        proxy.history.last().map(|result| result.delay)
    }

    // Guards against empty pages after a core restart and after the app starts again.
    #[tokio::test]
    async fn the_last_delay_survives_the_core_and_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("delays.json");
        let cache = DelayCache::open(&path);
        cache.fill(std::iter::once(&mut server(vec![DelayResult { time: ago(1), delay: 123 }])));
        assert_eq!(shown(&cache), Some(123));
        cache.save();
        assert_eq!(shown(&DelayCache::open(&path)), Some(123));
    }

    // Guards against a delay from another day shown as current, and against a broken file that stops the
    // app or drops every other entry.
    #[tokio::test]
    async fn old_and_broken_entries_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("delays.json");
        std::fs::write(&path, r#"{"version":1,"servers":{"Paris":{"del"#).unwrap();
        assert_eq!(shown(&DelayCache::open(&path)), None);
        let entries = |time: String| {
            format!(r#"{{"version":1,"servers":{{"X":5,"Paris":{{"delay":77,"time":"{time}"}}}}}}"#)
        };
        std::fs::write(&path, entries(ago(25))).unwrap();
        assert_eq!(shown(&DelayCache::open(&path)), None);
        std::fs::write(&path, entries(ago(23))).unwrap();
        assert_eq!(shown(&DelayCache::open(&path)), Some(77));
    }

    // Guards against the disk being written for every single result.
    #[tokio::test(start_paused = true)]
    async fn a_burst_of_results_is_one_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("delays.json");
        let cache = DelayCache::open(&path);
        cache.remember([("A", 1)]);
        tokio::time::sleep(SAVE_DELAY / 2).await;
        cache.remember([("B", 2)]);
        assert!(!path.exists());
        tokio::time::sleep(SAVE_DELAY).await;
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"A\"") && text.contains("\"B\""));
        std::fs::remove_file(&path).unwrap();
        tokio::time::sleep(SAVE_DELAY * 2).await;
        assert!(!path.exists());
    }

    // Guards against the address file growing with every server ever used.
    #[tokio::test]
    async fn the_oldest_addresses_go_first() {
        let dir = tempfile::tempdir().unwrap();
        let cache = AddressCache::open(&dir.path().join("addresses.json"));
        for i in 0..=MAX_ADDRESSES {
            cache.remember(&format!("S{i}"), AddressInfo { ip: "1.1.1.1".into(), ..Default::default() });
        }
        assert!(cache.get("S0").is_none());
        assert!(cache.get("S1").is_some());
    }
}
