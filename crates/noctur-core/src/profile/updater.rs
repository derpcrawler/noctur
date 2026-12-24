//! Updating subscriptions when their time has come.

use std::sync::Weak;
use std::time::Duration;

use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;

use super::ProfileItem;
use crate::cache::now_ms;
use crate::event::Event;
use crate::noctur::Noctur;

fn is_due(item: &ProfileItem, now: i64) -> bool {
    item.is_remote() && item.auto_update && item.interval > 0 && now - item.updated >= item.interval * 60_000
}

/// A subscription whose last updates failed.
struct Failed {
    /// Its entry in the list, which a failed update does not change.
    item: ProfileItem,
    times: usize,
    at: i64,
}

impl Failed {
    /// Its server is not asked again yet. A clock set back does not make the pause longer.
    fn pauses(&self, pauses: &[Duration; 3], now: i64) -> bool {
        let pause = pauses[self.times.clamp(1, pauses.len()) - 1].as_millis() as i64;
        (self.at..self.at + pause).contains(&now)
    }
}

/// Looks for due subscriptions from the first ready core on, for as long as Noctur is open. One whose
/// update fails is tried again after a pause that grows with each failure. A connection that comes up or
/// goes off ends the pauses, since the server may be within reach by the new way. An update the user asks
/// for does not come through here and never waits.
pub async fn run(noctur: Weak<Noctur>, mut events: Receiver<Event>) {
    loop {
        match events.recv().await {
            Ok(Event::ProvidersReady) => break,
            Err(RecvError::Closed) => return,
            _ => {}
        }
    }
    let Some(limits) = noctur.upgrade().map(|noctur| noctur.limits.clone()) else { return };
    tokio::time::sleep(limits.first_update_check).await;
    let mut failed: Vec<Failed> = Vec::new();
    loop {
        let Some(noctur) = noctur.upgrade().filter(|noctur| !noctur.is_shutting_down()) else { return };
        let mut due = noctur.profiles().items;
        due.retain(|item| is_due(item, now_ms()));
        // One that was updated or removed meanwhile, or that the user changed, starts over.
        failed.retain(|failed| due.contains(&failed.item));
        for item in due {
            let before = failed.iter().position(|failed| failed.item == item);
            if before.is_some_and(|i| failed[i].pauses(&limits.update_pauses, now_ms())) {
                continue;
            }
            if let Err(e) = noctur.update_subscription(&item.id).await {
                noctur.log.note("Profiles", &format!("updating {} failed: {e}", item.id));
                let times = before.map_or(0, |i| failed.swap_remove(i).times) + 1;
                failed.push(Failed { item, times, at: now_ms() });
            }
        }
        drop(noctur);
        let next_look = tokio::time::sleep(limits.update_check);
        tokio::pin!(next_look);
        loop {
            tokio::select! {
                () = &mut next_look => break,
                event = events.recv() => match event {
                    Ok(Event::Connected(_)) | Err(RecvError::Lagged(_)) => failed.clear(),
                    Ok(_) => {}
                    Err(RecvError::Closed) => return,
                },
            }
        }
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
