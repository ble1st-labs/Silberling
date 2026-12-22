//! Line format, parsed again by the in-app viewer (`LogLineParser.kt`) — keep both in sync:
//!
//! `2026-09-21 14:03:22.123 +000012.345678 I   4711 main             usb::bot             | message`
//!
//! date, time, monotonic seconds since init, level letter, tid, thread, module, ` | `, message.
//! Thread and module never contain whitespace (see [`sanitize`]), so the prefix splits cleanly.

use std::time::Duration;

use chrono::{Datelike, Timelike};

use super::Level;

pub struct WallClock {
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    millis: u32,
}

impl WallClock {
    pub fn now() -> WallClock {
        let now = chrono::Local::now();
        WallClock {
            year: now.year(),
            month: now.month(),
            day: now.day(),
            hour: now.hour(),
            minute: now.minute(),
            second: now.second(),
            millis: now.nanosecond() / 1_000_000,
        }
    }

    /// `2026-09-21 14:03:22`, local time.
    pub fn date_time(&self) -> String {
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", self.year, self.month, self.day, self.hour, self.minute, self.second)
    }
}

pub fn prefix(clock: &WallClock, since_start: Duration, level: Level, tid: i32, thread: &str, module: &str) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} +{:013.6} {} {:>6} {:<16} {:<20}",
        clock.year,
        clock.month,
        clock.day,
        clock.hour,
        clock.minute,
        clock.second,
        clock.millis,
        since_start.as_secs_f64(),
        level.letter(),
        tid,
        sanitize(thread),
        sanitize(module),
    )
}

/// One output line per message line, each with the full prefix.
pub fn block(prefix: &str, message: &str) -> String {
    let mut out = String::with_capacity(message.len() + prefix.len() + 8);
    for line in message.split('\n') {
        out.push_str(prefix);
        out.push_str(" | ");
        out.push_str(line.trim_end_matches('\r'));
        out.push('\n');
    }
    out
}

pub fn sanitize(value: &str) -> String {
    if value.is_empty() {
        return "-".to_string();
    }
    value.chars().map(|c| if c.is_whitespace() || c == '|' { '_' } else { c }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock() -> WallClock {
        WallClock { year: 2026, month: 9, day: 21, hour: 14, minute: 3, second: 22, millis: 7 }
    }

    #[test]
    fn prefix_has_seven_whitespace_separated_fields() {
        let p = prefix(&clock(), Duration::from_micros(12_345_678), Level::Info, 4711, "Default Dispatcher", "usb::bot");
        assert!(p.starts_with("2026-09-21 14:03:22.007 +000012.345678 I   4711 Default_Dispatcher usb::bot"));
        assert_eq!(p.split_whitespace().count(), 7);
    }

    #[test]
    fn block_prefixes_every_line() {
        let b = block("PFX", "eins\r\nzwei\ndrei");
        assert_eq!(b, "PFX | eins\nPFX | zwei\nPFX | drei\n");
    }

    #[test]
    fn sanitize_replaces_separators() {
        assert_eq!(sanitize("a b|c"), "a_b_c");
        assert_eq!(sanitize(""), "-");
    }
}
