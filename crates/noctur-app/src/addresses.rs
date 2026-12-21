//! When the address tiles look something up, and what becomes of the answers.
//!
//! An address is kept for ten minutes, the proxied one for each server, and a failed lookup leaves the last
//! one in place. The IPv6 line comes by a request of its own. It may be missing at first, while a route is
//! still coming up, so it is asked for once more at the next check.

use std::collections::HashSet;

use noctur_core::address::AddressInfo;

use crate::model::{AddressTile, Side};

const KEPT_MS: i64 = 10 * 60_000;

/// What to ask for now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Questions {
    pub address: bool,
    pub ipv6: bool,
}

#[derive(Debug, Default)]
pub struct Lookup {
    /// When the shown address was looked up.
    at: i64,
    /// The server the shown address belongs to; empty for "Your IP".
    server: String,
    /// The lookups, by their time, whose IPv6 line was asked for a second time.
    asked_again: HashSet<i64>,
    /// An IPv6 line that came before its address.
    early: Option<String>,
}

impl Lookup {
    /// Shows what is known for `server`, with the time of its lookup.
    pub fn turn_to(&mut self, tile: &mut AddressTile, server: &str, known: Option<(AddressInfo, i64)>) {
        if self.server == server && tile.info.is_some() {
            return;
        }
        self.server = server.into();
        self.early = None;
        tile.failed = false;
        (tile.info, self.at) = known.map_or((None, 0), |(info, at)| (Some(info), at));
    }

    /// Whether something is missing or old. `forced` by the button in the tile.
    pub fn check(&mut self, side: Side, tile: &mut AddressTile, now: i64, forced: bool) -> Questions {
        if tile.busy {
            return Questions::default();
        }
        if let (Some(info), false) = (&tile.info, forced || now - self.at >= KEPT_MS) {
            let again = info.ipv6.is_none() && self.asked_again.insert(self.at);
            return Questions { address: false, ipv6: again };
        }
        tile.busy = true;
        self.early = None;
        // The direct address often brings its IPv6 line along.
        Questions { address: true, ipv6: side == Side::Proxied }
    }

    /// Takes an answer. True when the IPv6 line has to be asked for now. An answer for a server that is not
    /// in use any more is dropped; the caller checks again then.
    pub fn answer(
        &mut self,
        side: Side,
        tile: &mut AddressTile,
        server: &str,
        info: Option<AddressInfo>,
        now: i64,
    ) -> bool {
        tile.busy = false;
        if server != self.server {
            return false;
        }
        tile.failed = info.is_none();
        let Some(mut info) = info else { return false };
        let known = tile.info.take().and_then(|old| old.ipv6);
        let complete = info.ipv6.is_some();
        info.ipv6 = info.ipv6.or(self.early.take()).or(known);
        tile.info = Some(info);
        self.at = now;
        !complete && side == Side::Direct
    }

    /// Takes the answer about the IPv6 line. True when it is the one to keep for the server.
    pub fn answer_ipv6(&mut self, tile: &mut AddressTile, server: &str, ipv6: Option<String>) -> bool {
        let Some(ipv6) = ipv6.filter(|_| server == self.server) else { return false };
        match &mut tile.info {
            Some(info) => info.ipv6 = Some(ipv6.clone()),
            None => self.early = Some(ipv6.clone()),
        }
        if tile.busy {
            self.early = Some(ipv6);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(ip: &str) -> AddressInfo {
        AddressInfo { ip: ip.into(), ..Default::default() }
    }

    // Guards against the address of the server used before shown for the new one.
    #[test]
    fn an_answer_for_another_server_is_dropped() {
        let (mut lookup, mut tile) = (Lookup::default(), AddressTile::default());
        lookup.turn_to(&mut tile, "Tokyo", None);
        assert!(lookup.check(Side::Proxied, &mut tile, 0, false).address);
        lookup.turn_to(&mut tile, "Berlin", None);
        lookup.answer(Side::Proxied, &mut tile, "Tokyo", Some(info("1.1.1.1")), 0);
        assert_eq!(tile.info, None);
        assert!(lookup.check(Side::Proxied, &mut tile, 1, false).address);
    }

    // Guards against an IPv6 line lost because it came before its address, and against a network without
    // IPv6 that is asked about it every minute.
    #[test]
    fn the_ipv6_line_is_kept_and_asked_for_twice_at_most() {
        let (mut lookup, mut tile) = (Lookup::default(), AddressTile::default());
        lookup.turn_to(&mut tile, "Tokyo", None);
        lookup.check(Side::Proxied, &mut tile, 0, false);
        lookup.answer_ipv6(&mut tile, "Tokyo", Some("2001::1".into()));
        lookup.answer(Side::Proxied, &mut tile, "Tokyo", Some(info("1.1.1.1")), 5);
        assert_eq!(tile.info.as_ref().unwrap().ipv6.as_deref(), Some("2001::1"));

        let (mut lookup, mut tile) = (Lookup::default(), AddressTile::default());
        lookup.check(Side::Direct, &mut tile, 0, false);
        assert!(lookup.answer(Side::Direct, &mut tile, "", Some(info("1.1.1.1")), 5));
        let asked: Vec<bool> =
            (1..4).map(|i| lookup.check(Side::Direct, &mut tile, i * 60_000, false).ipv6).collect();
        assert_eq!(asked, [true, false, false]);
        assert!(lookup.check(Side::Direct, &mut tile, 5 + KEPT_MS, false).address);
    }
}
