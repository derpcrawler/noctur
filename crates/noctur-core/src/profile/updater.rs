//! Updating subscriptions when their time has come.

use std::sync::Weak;

use super::ProfileItem;
use crate::cache::now_ms;
use crate::event::Event;
use crate::noctur::Noctur;

fn is_due(item: &ProfileItem, now: i64) -> bool {
    item.is_remote() && item.auto_update && item.interval > 0 && now - item.updated >= item.interval * 60_000
}

/// Looks for due subscriptions from the first ready core on, for as long as Noctur is open. One whose
/// update fails is tried again at the next look.
pub async fn run(noctur: Weak<Noctur>, mut events: tokio::sync::broadcast::Receiver<Event>) {
    loop {
        match events.recv().await {
            Ok(Event::ProvidersReady) => break,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            _ => {}
        }
    }
    let Some(limits) = noctur.upgrade().map(|noctur| noctur.limits.clone()) else { return };
    drop(events);
    tokio::time::sleep(limits.first_update_check).await;
    loop {
        let Some(noctur) = noctur.upgrade().filter(|noctur| !noctur.is_shutting_down()) else { return };
        for item in noctur.profiles().items {
            if is_due(&item, now_ms())
                && let Err(e) = noctur.update_subscription(&item.id).await
            {
                noctur.log.note("Profiles", &format!("updating {} failed: {e}", item.id));
            }
        }
        drop(noctur);
        tokio::time::sleep(limits.update_check).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a subscription that never updates, or one that is asked for all the time.
    #[test]
    fn a_subscription_is_due_after_its_interval() {
        let item = ProfileItem {
            url: Some("https://example.com".into()),
            auto_update: true,
            interval: 60,
            updated: 1_000_000,
            ..Default::default()
        };
        let hour = 60 * 60_000;
        assert!(!is_due(&item, 1_000_000 + hour - 1));
        assert!(is_due(&item, 1_000_000 + hour));
        let later = 1_000_000 + 10 * hour;
        assert!(!is_due(&ProfileItem { interval: 0, ..item.clone() }, later));
        assert!(!is_due(&ProfileItem { auto_update: false, ..item.clone() }, later));
        assert!(!is_due(&ProfileItem { url: None, ..item }, later));
    }
}
