// SPDX-License-Identifier: GPL-2.0-or-later
//! The period of a pane: clamping it to a keymap snapshot's active window,
//! the date and time picker, and the snapshot list.

use pipette_stats::{LocalZone, RangeMs, js};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Boundaries {
    pub lo: f64,
    pub hi: f64,
}

/// A snapshot is active from when it was saved until the next one, or now.
pub fn snapshot_boundaries(
    selected_saved_at: Option<f64>,
    saved_ats: &[f64],
    now_ms: f64,
) -> Option<Boundaries> {
    let selected = selected_saved_at?;
    let mut sorted = saved_ats.to_vec();
    sorted.sort_by(|a, b| js::compare(*a, *b));
    let index = sorted.iter().position(|&at| at == selected)?;
    Some(Boundaries { lo: sorted[index], hi: sorted.get(index + 1).copied().unwrap_or(now_ms) })
}

/// The whole active window of a snapshot.
pub fn range_for_snapshot(saved_at: f64, saved_ats: &[f64], now_ms: f64) -> Option<RangeMs> {
    snapshot_boundaries(Some(saved_at), saved_ats, now_ms).map(|b| RangeMs::new(b.lo, b.hi))
}

pub fn clamp_range_to_boundaries(range: RangeMs, bounds: Option<Boundaries>) -> RangeMs {
    let Some(Boundaries { lo, hi }) = bounds else { return range };
    RangeMs::new(js::min(js::max(range.from_ms, lo), hi), js::min(js::max(range.to_ms, lo), hi))
}

/// The options of the snapshot select.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotOptions {
    /// Shown as the current keymap.
    pub latest: Option<f64>,
    /// The others, newest first, shown by their time.
    pub older: Vec<f64>,
    pub selected: Option<f64>,
}

pub fn snapshot_options(saved_ats: &[f64], selected: Option<f64>) -> SnapshotOptions {
    let mut sorted = saved_ats.to_vec();
    sorted.sort_by(|a, b| js::compare(*a, *b));
    let latest = sorted.pop();
    let older: Vec<f64> = sorted.into_iter().rev().collect();
    let selected =
        latest.map(|latest| selected.filter(|&s| s == latest || older.contains(&s)).unwrap_or(latest));
    SnapshotOptions { latest, older, selected }
}

/// `HH:mm` of a time input.
pub fn format_clock(zone: &LocalZone, ms: f64) -> String {
    zone.parts(ms).map_or_else(|| "NaN:NaN".to_owned(), |p| format!("{:02}:{:02}", p.hour, p.minute))
}

/// The button of the picker: `yyyy/MM/dd HH:mm - yyyy/MM/dd HH:mm`.
pub fn format_picker_range(zone: &LocalZone, range: RangeMs) -> String {
    let format = |ms: f64| {
        zone.parts(ms).map_or_else(String::new, |p| {
            format!("{:04}/{:02}/{:02} {:02}:{:02}", p.year, p.month, p.day, p.hour, p.minute)
        })
    };
    format!("{} - {}", format(range.from_ms), format(range.to_ms))
}

/// The time on the day of `day_ms` that `H:mm` text names.
pub fn combine_day_and_time(zone: &LocalZone, day_ms: f64, clock: &str) -> Option<f64> {
    let (hours, minutes) = clock.split_once(':')?;
    let digits =
        |s: &str, min: usize| s.len() >= min && s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(hours, 1) || !digits(minutes, 2) {
        return None;
    }
    let (hours, minutes): (i64, i64) = (hours.parse().ok()?, minutes.parse().ok()?);
    if hours > 23 || minutes > 59 {
        return None;
    }
    let day = zone.parts(day_ms)?;
    Some(zone.time_ms(day.year, day.month - 1, day.day, hours, minutes))
}

/// The range after picking both days, clamped to the snapshot and to now.
pub fn range_from_picked_days(
    zone: &LocalZone,
    current: RangeMs,
    from_day_ms: f64,
    to_day_ms: f64,
    bounds: Option<Boundaries>,
    now_ms: f64,
) -> Option<RangeMs> {
    let from = combine_day_and_time(zone, from_day_ms, &format_clock(zone, current.from_ms))?;
    let to = combine_day_and_time(zone, to_day_ms, &format_clock(zone, current.to_ms))?;
    let hi = bounds.map_or(now_ms, |b| b.hi);
    let lo = bounds.map_or(f64::NEG_INFINITY, |b| b.lo);
    let from = js::min(js::max(from, lo), hi);
    let to = js::min(js::max(to, from), hi);
    Some(RangeMs::new(from, to))
}

/// The range after editing the start time.
pub fn range_with_from_time(
    zone: &LocalZone,
    current: RangeMs,
    clock: &str,
    bounds: Option<Boundaries>,
) -> Option<RangeMs> {
    let ms = combine_day_and_time(zone, current.from_ms, clock)?;
    let lo = bounds.map_or(f64::NEG_INFINITY, |b| b.lo);
    Some(RangeMs::new(js::min(js::max(ms, lo), current.to_ms), current.to_ms))
}

/// The range after editing the end time.
pub fn range_with_to_time(
    zone: &LocalZone,
    current: RangeMs,
    clock: &str,
    bounds: Option<Boundaries>,
    now_ms: f64,
) -> Option<RangeMs> {
    let ms = combine_day_and_time(zone, current.to_ms, clock)?;
    let hi = bounds.map_or(now_ms, |b| b.hi);
    Some(RangeMs::new(current.from_ms, js::min(js::max(ms, current.from_ms), hi)))
}

/// The first and last day the calendar lets the user pick (their local
/// midnights); `None` for no lower limit.
pub fn selectable_days(zone: &LocalZone, bounds: Option<Boundaries>, now_ms: f64) -> (Option<f64>, f64) {
    match bounds {
        Some(b) => (Some(zone.day_start_ms(b.lo)), zone.day_start_ms(b.hi)),
        None => (None, zone.day_start_ms(now_ms)),
    }
}
