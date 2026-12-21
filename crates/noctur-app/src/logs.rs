//! The core's log as the Logs page keeps it: the last 500 lines, each with the time it came.

use std::collections::VecDeque;

/// How many lines are kept; the oldest go first.
pub const KEPT: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Counts every line from the start, so a held view knows which lines it had.
    pub number: u64,
    /// "info", "warning", "error" or "debug".
    pub level: String,
    pub payload: String,
    pub time: String,
}

#[derive(Debug)]
pub struct Logs {
    pub lines: VecDeque<Line>,
    next: u64,
    /// With following off the page keeps the lines it had, as in 1.5; new ones are still kept.
    pub follow: bool,
    held: u64,
}

impl Default for Logs {
    fn default() -> Self {
        Logs { lines: VecDeque::new(), next: 0, follow: true, held: 0 }
    }
}

impl Logs {
    pub fn take(&mut self, level: String, payload: String, time: String) {
        self.lines.push_back(Line { number: self.next, level, payload, time });
        self.next += 1;
        while self.lines.len() > KEPT {
            self.lines.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.held = self.next;
    }

    pub fn set_follow(&mut self, on: bool) {
        self.follow = on;
        self.held = self.next;
    }

    /// The lines the page shows: those with `filter` in their text or level, case ignored.
    pub fn shown<'a>(&'a self, filter: &'a str) -> impl Iterator<Item = &'a Line> + 'a {
        let filter = filter.to_lowercase();
        let until = if self.follow { u64::MAX } else { self.held };
        self.lines.iter().filter(move |line| {
            line.number < until
                && (filter.is_empty()
                    || line.payload.to_lowercase().contains(&filter)
                    || line.level.to_lowercase().contains(&filter))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against the held view moving: with following off, lines that come later stay out of view
    // until following is on again, and are not lost.
    #[test]
    fn a_held_view_keeps_its_lines_and_loses_none() {
        let mut logs = Logs::default();
        logs.take("info".into(), "first".into(), String::new());
        logs.set_follow(false);
        logs.take("info".into(), "second".into(), String::new());
        assert_eq!(logs.shown("").map(|line| line.payload.as_str()).collect::<Vec<_>>(), ["first"]);
        logs.set_follow(true);
        assert_eq!(logs.shown("").count(), 2);
    }

    // Guards against an endless log: past 500 lines the oldest go.
    #[test]
    fn the_oldest_lines_go_past_the_limit() {
        let mut logs = Logs::default();
        for i in 0..KEPT + 3 {
            logs.take("info".into(), i.to_string(), String::new());
        }
        assert_eq!(logs.lines.len(), KEPT);
        assert_eq!(logs.lines[0].payload, "3");
    }
}
