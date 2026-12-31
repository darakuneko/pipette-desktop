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

fn read(text: &str) -> Option<i64> {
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
