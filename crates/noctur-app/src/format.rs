//! How amounts and times are written.

const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

/// An amount in four characters, so that a number that changes every second keeps its width: "0.00",
/// "11.4", " 164". The unit stands apart.
fn four(bytes: u64) -> (String, &'static str) {
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    // Chosen after rounding: 9.999 is "10.0" and not "10.00".
    let number = [2, 1]
        .into_iter()
        .map(|digits| format!("{value:.digits$}"))
        .find(|text| text.len() <= 4)
        .unwrap_or_else(|| format!("{value:.0}"));
    (number, UNITS[unit])
}

/// A speed: "1.98 MB/s", "164 KB/s". Its number has at most four characters; a readout that must keep
/// still gets a fixed width from its layout (`SPEED_15`), as a space in front of a short number would
/// show as a gap after the arrow.
pub fn speed(bytes: u64) -> String {
    let (number, unit) = four(bytes);
    format!("{number} {unit}/s")
}

/// The width of the widest speed, "1023 MB/s", in Noctur Fixed at 15 points (Regular 81.8, Medium 82.4).
pub const SPEED_15: f32 = 83.0;

/// "111 MB".
pub fn amount(bytes: u64) -> String {
    let (number, unit) = four(bytes);
    format!("{number} {unit}")
}

/// An amount of a plan, as 1.5.5's plan card writes it: one decimal from MB up, "259.1 GB", "500.0 GB".
pub fn plan(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 B".into();
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit > 1 { format!("{value:.1} {}", UNITS[unit]) } else { format!("{value:.0} {}", UNITS[unit]) }
}

/// "01:02:03".
pub fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a speed wider than its readout's room, as "10.00 KB/s" between "9.99" and "10.1"
    // would be.
    #[test]
    fn a_speed_has_at_most_four_characters_before_its_unit() {
        let kib = 1024.0_f64;
        let shown = [0.0, 9.994 * kib, 9.999 * kib, 99.96 * kib, 1023.4 * kib, kib.powi(6)]
            .map(|bytes| speed(bytes as u64));
        assert_eq!(shown, ["0.00 B/s", "9.99 KB/s", "10.0 KB/s", "100 KB/s", "1023 KB/s", "1048576 TB/s"]);
    }
}
