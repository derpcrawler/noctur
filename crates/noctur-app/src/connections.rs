//! The core's connections as the Connections page keeps them: the open ones with their speeds, and the
//! closed ones, up to 300, as in 1.5.

use std::cmp::Ordering;
use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use noctur_core::api::{Connection, Connections};

/// How many closed connections are kept; the oldest go first.
pub const KEPT_CLOSED: usize = 300;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub item: Connection,
    /// Bytes a second since the list before.
    pub down_speed: u64,
    pub up_speed: u64,
    pub active: bool,
}

impl Entry {
    /// What the connection goes to: its host, the host the core read from it, or an address.
    pub fn destination(&self) -> &str {
        let info = &self.item.metadata;
        [&info.host, &info.sniff_host, &info.destination_ip, &info.remote_destination]
            .into_iter()
            .find(|text| !text.is_empty())
            .map_or("", String::as_str)
    }

    /// The process a connection belongs to on the page: its path, its name, or the address it came from.
    pub fn process_key(&self) -> &str {
        let info = &self.item.metadata;
        [&info.process_path, &info.process, &info.source_ip]
            .into_iter()
            .find(|text| !text.is_empty())
            .map_or("", String::as_str)
    }

    pub fn process_name(&self) -> &str {
        let info = &self.item.metadata;
        if info.process.is_empty() { &info.source_ip } else { &info.process }
    }

    /// Seconds since 1970 when the connection was made; 0 when the core gave no time.
    pub fn started(&self) -> i64 {
        chrono::DateTime::parse_from_rfc3339(&self.item.start).map_or(0, |at| at.timestamp())
    }

    /// "DomainSuffix(youtube.com)".
    pub fn rule(&self) -> String {
        let item = &self.item;
        if item.rule_payload.is_empty() {
            item.rule.clone()
        } else {
            format!("{}({})", item.rule, item.rule_payload)
        }
    }

    /// "Tun(TCP)".
    pub fn kind(&self) -> String {
        format!("{}({})", self.item.metadata.kind, self.item.metadata.network.to_uppercase())
    }
}

/// The connections of one process, for the first level of the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Process {
    pub key: String,
    pub name: String,
    pub active: usize,
    pub closed: usize,
    pub down: u64,
    pub up: u64,
    pub down_speed: u64,
    pub up_speed: u64,
}

#[derive(Debug, Default)]
pub struct Tracker {
    pub active: Vec<Entry>,
    /// Oldest first.
    pub closed: VecDeque<Entry>,
    /// While paused the lists stay as they are; the totals go on.
    pub paused: bool,
    pub down_total: u64,
    pub up_total: u64,
    last: Option<Instant>,
}

impl Tracker {
    /// Takes the core's newest list, which came at `now`.
    pub fn take(&mut self, list: Connections, now: Instant) {
        self.down_total = list.download_total;
        self.up_total = list.upload_total;
        if self.paused {
            return;
        }
        // Speeds divide by the time between two lists, which the core sends every 500 ms by default.
        let per_second = self.last.map(|at| 1.0 / now.duration_since(at).as_secs_f64().max(0.001));
        let mut before: Vec<Option<Entry>> = std::mem::take(&mut self.active).into_iter().map(Some).collect();
        let at: HashMap<String, usize> = before
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| entry.as_ref().map(|entry| (entry.item.id.clone(), i)))
            .collect();
        for mut item in list.connections {
            if item.metadata.kind == "Inner" {
                item.metadata.process = "mihomo".into();
                item.metadata.process_path = "mihomo".into();
            }
            let previous = at.get(&item.id).and_then(|i| before[*i].take());
            let rate = |now: u64, then: u64, per_second: f64| {
                (now.saturating_sub(then) as f64 * per_second).round() as u64
            };
            let (down_speed, up_speed) = match (previous, per_second) {
                (Some(previous), Some(per_second)) => (
                    rate(item.download, previous.item.download, per_second),
                    rate(item.upload, previous.item.upload, per_second),
                ),
                _ => (0, 0),
            };
            self.active.push(Entry { item, down_speed, up_speed, active: true });
        }
        // What is no longer listed has closed, in the order it was listed.
        for mut gone in before.into_iter().flatten() {
            gone.active = false;
            gone.down_speed = 0;
            gone.up_speed = 0;
            self.closed.push_back(gone);
        }
        while self.closed.len() > KEPT_CLOSED {
            self.closed.pop_front();
        }
        self.last = Some(now);
    }

    /// Each process with its connections, those with the most open ones first, then the most traffic.
    pub fn processes(&self) -> Vec<Process> {
        let mut list: Vec<Process> = Vec::new();
        let mut at: HashMap<&str, usize> = HashMap::new();
        for entry in self.active.iter().chain(&self.closed) {
            let key = entry.process_key();
            let i = *at.entry(key).or_insert_with(|| {
                list.push(Process {
                    key: key.to_owned(),
                    name: entry.process_name().to_owned(),
                    active: 0,
                    closed: 0,
                    down: 0,
                    up: 0,
                    down_speed: 0,
                    up_speed: 0,
                });
                list.len() - 1
            });
            let process = &mut list[i];
            if entry.active {
                process.active += 1;
                process.down_speed += entry.down_speed;
                process.up_speed += entry.up_speed;
            } else {
                process.closed += 1;
            }
            process.down += entry.item.download;
            process.up += entry.item.upload;
        }
        list.sort_by(|a, b| b.active.cmp(&a.active).then((b.down + b.up).cmp(&(a.down + a.up))));
        list
    }

    pub fn forget_closed(&mut self, id: &str) {
        self.closed.retain(|entry| entry.item.id != id);
    }
}

/// The order of the list view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrderBy {
    #[default]
    Time,
    Upload,
    Download,
    UploadSpeed,
    DownloadSpeed,
    Process,
}

impl OrderBy {
    pub const ALL: [OrderBy; 6] = [
        OrderBy::Download,
        OrderBy::Upload,
        OrderBy::DownloadSpeed,
        OrderBy::UploadSpeed,
        OrderBy::Time,
        OrderBy::Process,
    ];

    pub fn key(self) -> &'static str {
        match self {
            OrderBy::Time => "time",
            OrderBy::Upload => "upload",
            OrderBy::Download => "download",
            OrderBy::UploadSpeed => "uploadSpeed",
            OrderBy::DownloadSpeed => "downloadSpeed",
            OrderBy::Process => "process",
        }
    }

    pub fn read(key: Option<&str>) -> Self {
        OrderBy::ALL.into_iter().find(|order| Some(order.key()) == key).unwrap_or_default()
    }
}

/// Sorts as 1.5 does: "ascending" puts the newest first by time, and the smallest first otherwise.
pub fn sort(list: &mut [&Entry], by: OrderBy, ascending: bool) {
    let compare = |a: &&Entry, b: &&Entry| -> Ordering {
        match by {
            OrderBy::Time => b.started().cmp(&a.started()),
            OrderBy::Upload => a.item.upload.cmp(&b.item.upload),
            OrderBy::Download => a.item.download.cmp(&b.item.download),
            OrderBy::UploadSpeed => a.up_speed.cmp(&b.up_speed),
            OrderBy::DownloadSpeed => a.down_speed.cmp(&b.down_speed),
            OrderBy::Process => {
                a.item.metadata.process.to_lowercase().cmp(&b.item.metadata.process.to_lowercase())
            }
        }
    };
    if ascending { list.sort_by(compare) } else { list.sort_by(|a, b| compare(b, a)) }
}

/// Whether a connection has `filter` in what the page shows of it, case ignored.
pub fn matches(entry: &Entry, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    let info = &entry.item.metadata;
    let chain = entry.item.chains.first().map_or("", String::as_str);
    let fields = [
        info.process.as_str(),
        &info.host,
        &info.sniff_host,
        &info.destination_ip,
        &info.remote_destination,
        &info.source_ip,
        chain,
        &entry.item.rule,
        &entry.item.rule_payload,
    ];
    // As in 1.5, the fields are one text, so a search may reach across two of them.
    let joined = fields.iter().filter(|field| !field.is_empty()).copied().collect::<Vec<_>>().join(" ");
    joined.to_lowercase().contains(&filter.to_lowercase())
}

/// The columns of the table view, in their order, with their width in pixels and whether 1.5 shows them
/// at first. The widths are 1.5's, but for the first three, which are wider for their headers and
/// for the status.
pub const COLUMNS: [(&str, f32, bool); 21] = [
    ("status", 112.0, true),
    ("establishTime", 150.0, true),
    ("type", 140.0, true),
    ("host", 200.0, true),
    ("sniffHost", 200.0, false),
    ("process", 150.0, true),
    ("processPath", 250.0, false),
    ("rule", 150.0, true),
    ("proxyChain", 150.0, true),
    ("sourceIP", 140.0, false),
    ("sourcePort", 100.0, false),
    ("destinationPort", 100.0, true),
    ("inboundIP", 140.0, false),
    ("inboundPort", 100.0, false),
    ("downloadSpeed", 110.0, true),
    ("uploadSpeed", 110.0, true),
    ("download", 100.0, true),
    ("upload", 100.0, true),
    ("dscp", 80.0, false),
    ("remoteDestination", 200.0, false),
    ("dnsMode", 120.0, false),
];

/// A cell of the table as text, or a number to sort by where the text would sort wrongly.
pub enum Cell {
    Text(String),
    Number(i64, String),
}

impl Cell {
    pub fn text(&self) -> &str {
        match self {
            Cell::Text(text) | Cell::Number(_, text) => text,
        }
    }
}

pub fn cell(entry: &Entry, column: &str, ago: impl Fn(i64) -> String) -> Cell {
    let info = &entry.item.metadata;
    let or_dash = |text: &str| Cell::Text(if text.is_empty() { "-".into() } else { text.to_owned() });
    match column {
        "status" => Cell::Number(i64::from(entry.active), String::new()),
        "establishTime" => Cell::Number(entry.started(), ago(entry.started())),
        "type" => Cell::Text(entry.kind()),
        "host" => or_dash(&info.host),
        "sniffHost" => or_dash(&info.sniff_host),
        "process" if info.process.is_empty() => or_dash(""),
        "process" if info.uid > 0 => Cell::Text(format!("{}({})", info.process, info.uid)),
        "process" => or_dash(&info.process),
        "processPath" => or_dash(&info.process_path),
        "rule" => Cell::Text(entry.rule()),
        "proxyChain" => Cell::Text(entry.item.chains.iter().rev().cloned().collect::<Vec<_>>().join(">>")),
        "sourceIP" => or_dash(&info.source_ip),
        "sourcePort" => or_dash(&info.source_port),
        "destinationPort" => or_dash(&info.destination_port),
        "inboundIP" => or_dash(&info.inbound_ip),
        "inboundPort" => or_dash(&info.inbound_port),
        "downloadSpeed" => Cell::Number(entry.down_speed as i64, crate::format::speed(entry.down_speed)),
        "uploadSpeed" => Cell::Number(entry.up_speed as i64, crate::format::speed(entry.up_speed)),
        "download" => Cell::Number(entry.item.download as i64, crate::format::amount(entry.item.download)),
        "upload" => Cell::Number(entry.item.upload as i64, crate::format::amount(entry.item.upload)),
        "dscp" => Cell::Text(info.dscp.to_string()),
        "remoteDestination" => or_dash(&info.remote_destination),
        "dnsMode" => or_dash(&info.dns_mode),
        _ => Cell::Text(String::new()),
    }
}

/// Sorts the table by `column`, as 1.5's table does.
pub fn sort_table(list: &mut [&Entry], column: &str, ascending: bool) {
    let compare = |a: &&Entry, b: &&Entry| match (
        cell(a, column, |_| String::new()),
        cell(b, column, |_| String::new()),
    ) {
        (Cell::Number(a, _), Cell::Number(b, _)) => a.cmp(&b),
        (a, b) => a.text().to_lowercase().cmp(&b.text().to_lowercase()),
    };
    if ascending { list.sort_by(compare) } else { list.sort_by(|a, b| compare(b, a)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn connection(id: &str, process: &str, down: u64) -> Connection {
        let mut item = Connection { id: id.into(), download: down, ..Default::default() };
        item.metadata.process = process.into();
        item.metadata.process_path = format!("/Applications/{process}.app/Contents/MacOS/{process}");
        item
    }

    fn list(items: Vec<Connection>) -> Connections {
        Connections { connections: items, ..Default::default() }
    }

    // Guards against speeds counted per list in place of per second: lists come every 500 ms, so a
    // per-list count would show half the real speed.
    #[test]
    fn a_speed_is_per_second_whatever_the_time_between_lists() {
        let mut tracker = Tracker::default();
        let start = Instant::now();
        tracker.take(list(vec![connection("1", "Safari", 1000)]), start);
        tracker.take(list(vec![connection("1", "Safari", 1500)]), start + Duration::from_millis(500));
        assert_eq!(tracker.active[0].down_speed, 1000);
    }

    // Guards against losing a connection that ended: it moves to Closed, without a speed, and the
    // oldest closed ones go once there are more than 300.
    #[test]
    fn an_ended_connection_moves_to_closed_and_the_oldest_go() {
        let mut tracker = Tracker::default();
        let start = Instant::now();
        for i in 0..=KEPT_CLOSED {
            let at = start + Duration::from_millis(500 * i as u64);
            tracker.take(list(vec![connection(&i.to_string(), "Safari", 10)]), at);
        }
        tracker.take(list(vec![]), start + Duration::from_secs(1000));
        assert_eq!(tracker.closed.len(), KEPT_CLOSED);
        assert_eq!(tracker.closed[0].item.id, "1");
        assert!(tracker.closed.iter().all(|entry| !entry.active && entry.down_speed == 0));
        assert!(tracker.active.is_empty());
    }

    // Guards against a process listed twice, or with the wrong counts, when it has open and closed
    // connections; and against the order: open connections first, then traffic.
    #[test]
    fn processes_add_up_their_connections() {
        let mut tracker = Tracker::default();
        let start = Instant::now();
        tracker.take(list(vec![connection("1", "Safari", 10), connection("2", "Mail", 500)]), start);
        tracker.take(
            list(vec![connection("1", "Safari", 30), connection("3", "Safari", 5)]),
            start + Duration::from_secs(1),
        );
        let processes = tracker.processes();
        assert_eq!(processes.len(), 2);
        assert_eq!((processes[0].name.as_str(), processes[0].active, processes[0].closed), ("Safari", 2, 0));
        assert_eq!(processes[0].down, 35);
        assert_eq!((processes[1].name.as_str(), processes[1].active, processes[1].closed), ("Mail", 0, 1));
    }

    // Guards against 1.5's order of the list being turned around: "ascending" by time is newest first.
    #[test]
    fn ascending_by_time_puts_the_newest_first() {
        let entry = |id: &str, start: &str| Entry {
            item: Connection { id: id.into(), start: start.into(), ..Default::default() },
            down_speed: 0,
            up_speed: 0,
            active: true,
        };
        let (old, new) =
            (entry("old", "2026-12-18T00:10:58.8+03:00"), entry("new", "2026-12-18T00:11:00.123456+03:00"));
        let mut shown = vec![&old, &new];
        sort(&mut shown, OrderBy::Time, true);
        assert_eq!(shown[0].item.id, "new");
        sort(&mut shown, OrderBy::Time, false);
        assert_eq!(shown[0].item.id, "old");
    }
}
