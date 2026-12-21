//! Waiting for the core's providers after a start and after a reload. Groups and rules are complete only
//! then.
//!
//! The core prints "Start initial provider <name>" for each rule and proxy provider, or "Start initial
//! compatible provider default" when there are none. Waits run side by side: each start and reload has its
//! own, and one that fails ends only its own. After the time limit the API is asked instead, so a changed
//! log text cannot leave a wait open.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::oneshot;

use crate::error::Error;

#[derive(Clone, Default)]
pub struct ProviderTracker(Arc<Mutex<Waits>>);

#[derive(Default)]
struct Waits {
    last: u64,
    open: Vec<Open>,
}

struct Open {
    number: u64,
    /// No provider was expected, so the "default" line completes it.
    none_expected: bool,
    missing: HashSet<String>,
    end: oneshot::Sender<Result<(), Error>>,
}

/// One wait. Dropping it ends it.
pub struct ProviderWait {
    tracker: ProviderTracker,
    number: u64,
    end: oneshot::Receiver<Result<(), Error>>,
}

impl ProviderTracker {
    pub fn expect(&self, names: impl IntoIterator<Item = String>) -> ProviderWait {
        let (send, end) = oneshot::channel();
        let missing: HashSet<String> = names.into_iter().collect();
        let mut waits = self.waits();
        waits.last += 1;
        let number = waits.last;
        waits.open.push(Open { number, none_expected: missing.is_empty(), missing, end: send });
        ProviderWait { tracker: self.clone(), number, end }
    }

    /// Reads a line of the core's log.
    pub fn read(&self, line: &str) {
        let started = started_provider(line);
        let default = line.contains("Start initial compatible provider default");
        if started.is_none() && !default {
            return;
        }
        let mut waits = self.waits();
        let open = std::mem::take(&mut waits.open);
        for mut wait in open {
            let complete = match &started {
                Some(name) => wait.missing.remove(name) && wait.missing.is_empty(),
                None => wait.none_expected,
            };
            if complete {
                let _ = wait.end.send(Ok(()));
            } else {
                waits.open.push(wait);
            }
        }
    }

    /// Ends every wait; true when there was one.
    pub fn end_all(&self, reason: &Error) -> bool {
        let open = std::mem::take(&mut self.waits().open);
        let any = !open.is_empty();
        for wait in open {
            let _ = wait.end.send(Err(reason.clone()));
        }
        any
    }

    fn waits(&self) -> MutexGuard<'_, Waits> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ProviderWait {
    /// Ends when the core has started every provider, when the wait is ended, or at `limit`. The API still
    /// has to be asked after an Ok.
    pub async fn finished(mut self, limit: std::time::Duration) -> Result<(), Error> {
        match tokio::time::timeout(limit, &mut self.end).await {
            Ok(end) => end.unwrap_or(Err(Error::Overtaken)),
            Err(_) => Ok(()),
        }
    }
}

impl Drop for ProviderWait {
    fn drop(&mut self) {
        self.tracker.waits().open.retain(|wait| wait.number != self.number);
    }
}

/// The name in `msg="Start initial provider <name>"`. The core writes the message as a quoted Go string.
fn started_provider(line: &str) -> Option<String> {
    let (_, rest) = line.split_once("Start initial provider ")?;
    let mut name = String::new();
    let mut chars = rest.chars();
    loop {
        match chars.next()? {
            '"' => return Some(name),
            '\\' => {
                let digits = match chars.next()? {
                    'u' => 4,
                    'U' => 8,
                    'x' => 2,
                    'n' => {
                        name.push('\n');
                        continue;
                    }
                    't' => {
                        name.push('\t');
                        continue;
                    }
                    other => {
                        name.push(other);
                        continue;
                    }
                };
                let code: String = chars.by_ref().take(digits).collect();
                name.push(char::from_u32(u32::from_str_radix(&code, 16).ok()?)?);
            }
            c => name.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const DEFAULT: &str = "time=\"x\" level=info msg=\"Start initial compatible provider default\"";

    fn line(name: &str) -> String {
        format!("time=\"x\" level=info msg=\"Start initial provider {name}\"")
    }

    async fn done(wait: ProviderWait) -> bool {
        let long = Duration::from_secs(60);
        tokio::time::timeout(Duration::from_millis(10), wait.finished(long)).await.is_ok()
    }

    // Guards against pages that refresh before the providers have their servers, or never.
    #[tokio::test]
    async fn a_wait_ends_with_its_last_provider() {
        let tracker = ProviderTracker::default();
        let names = ["ads".to_owned(), "a \"b\" \u{200d}🇩🇪".to_owned()];
        let first = tracker.expect(names.clone());
        tracker.read(DEFAULT);
        tracker.read(&line("ads"));
        tracker.read(&line("ads"));
        assert!(!done(first).await);

        let second = tracker.expect(names);
        tracker.read(&line(r#"a \"b\" ‍\U0001f1e9\U0001f1ea"#));
        tracker.read(&line("ads"));
        assert!(done(second).await);

        let none = tracker.expect([]);
        tracker.read(DEFAULT);
        assert!(done(none).await);
    }

    // Guards against a reload that failed taking the refresh of a newer one with it.
    #[tokio::test]
    async fn waits_do_not_end_each_other() {
        let tracker = ProviderTracker::default();
        let older = tracker.expect([]);
        let newer = tracker.expect(["sub".to_owned()]);
        drop(older);
        tracker.read(&line("sub"));
        assert!(done(newer).await);
        assert!(!tracker.end_all(&Error::Overtaken));
    }
}
