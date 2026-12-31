// SPDX-License-Identifier: GPL-2.0-or-later
//! The dates the Settings and Data windows show, in the local time zone
//! (`formatDate`, `formatDateTime` and `formatDateShort` of
//! store-modal-shared.tsx). A text that is no date is shown as it is.

use pipette_stats::LocalZone;

fn parts(ms: i64) -> Option<pipette_stats::LocalParts> {
    LocalZone::system().parts(ms as f64)
}

/// `YYYY-MM-DD HH:MM:SS` of `ms` since the epoch.
pub(crate) fn seconds_of(ms: i64) -> Option<String> {
    parts(ms).map(|p| format!("{} {:02}:{:02}:{:02}", p.date(), p.hour, p.minute, p.second))
}

/// The time `text` says, as `new Date(text)` reads the forms the app and the
/// Hub write. The Hub's have a space between date and time
/// (`2026-01-01 00:00:15.000Z`); without a zone such a time is local.
pub(crate) fn read(text: &str) -> Option<i64> {
    if text.as_bytes().get(10) == Some(&b' ') {
        let ms = LocalZone::system().date_parse(&text.replacen(' ', "T", 1));
        return ms.is_finite().then_some(ms as i64);
    }
    pipette_notification::date_parse_ms(text)
}

/// `formatDate` of a stored time.
pub(crate) fn seconds(text: &str) -> String {
    read(text).and_then(seconds_of).unwrap_or_else(|| text.to_owned())
}

/// `formatDateTime` of `ms` since the epoch: without the seconds.
pub(crate) fn minutes_of(ms: i64) -> String {
    parts(ms).map(|p| format!("{} {:02}:{:02}", p.date(), p.hour, p.minute)).unwrap_or_else(|| ms.to_string())
}

/// `formatDateShort`: the day alone.
pub(crate) fn day(text: &str) -> String {
    read(text).and_then(parts).map(|p| p.date()).unwrap_or_else(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hub_s_times_with_a_space_are_read() {
        // 2026-01-01T00:00:15Z.
        let ms = 1_767_225_615_000;
        assert_eq!(read("2026-01-01 00:00:15.000Z"), Some(ms));
        assert_eq!(read("2026-01-01T00:00:15.000Z"), Some(ms));
        assert_eq!(seconds("2026-01-01 00:00:15.000Z"), seconds_of(ms).unwrap());
        // Without a zone the time is the clock's here.
        assert_eq!(seconds("2026-01-01 00:00:15"), "2026-01-01 00:00:15");
        assert_eq!(seconds("2026-01-01 later"), "2026-01-01 later");
    }
}
