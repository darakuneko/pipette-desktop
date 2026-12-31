// SPDX-License-Identifier: GPL-2.0-or-later
//! Time buckets of the trend charts, aligned to the local clock.

use crate::LocalZone;
use crate::js;

pub const MINUTE_MS: f64 = 60_000.0;
pub const HOUR_MS: f64 = 3_600_000.0;
pub const DAY_MS: f64 = 86_400_000.0;
pub const WEEK_MS: f64 = DAY_MS * 7.0;
/// Thirty days; a month bucket snaps to the calendar month.
pub const MONTH_MS: f64 = DAY_MS * 30.0;

/// The bucket widths a chart picks from, narrowest first.
pub const GRANULARITIES: [f64; 13] = [
    MINUTE_MS,
    MINUTE_MS * 5.0,
    MINUTE_MS * 10.0,
    MINUTE_MS * 15.0,
    MINUTE_MS * 30.0,
    HOUR_MS,
    HOUR_MS * 3.0,
    HOUR_MS * 6.0,
    HOUR_MS * 12.0,
    DAY_MS,
    DAY_MS * 3.0,
    WEEK_MS,
    MONTH_MS,
];

/// The granularity closest to `(to - from) / target_points` (40 for the
/// charts), the wider one on a tie.
pub fn pick_bucket_ms(from_ms: f64, to_ms: f64, target_points: f64) -> f64 {
    let span = js::max(MINUTE_MS, to_ms - from_ms);
    let raw = (span / js::max(1.0, target_points)).ceil();
    let mut best = GRANULARITIES[0];
    let mut best_diff = (raw - best).abs();
    for g in GRANULARITIES {
        let diff = (raw - g).abs();
        if diff < best_diff || (diff == best_diff && g > best) {
            best = g;
            best_diff = diff;
        }
    }
    best
}

/// The start of the bucket of width `bucket_ms` that holds `ms`: the local
/// clock for widths up to a day, a week's Monday, the first of a month.
pub fn snap_bucket_start_local(zone: &LocalZone, ms: f64, bucket_ms: f64) -> f64 {
    let Some(p) = zone.parts(ms) else {
        return if bucket_ms == DAY_MS * 3.0 || is_local_width(bucket_ms) {
            f64::NAN
        } else {
            (ms / bucket_ms).floor() * bucket_ms
        };
    };
    if bucket_ms < DAY_MS {
        let minutes_of_day = p.hour * 60 + p.minute;
        let bucket_min = js::max(1.0, js::round(bucket_ms / MINUTE_MS));
        let snapped = (minutes_of_day as f64 / bucket_min).floor() * bucket_min;
        return zone.time_ms(p.year, p.month - 1, p.day, 0, snapped as i64);
    }
    if bucket_ms == DAY_MS {
        return zone.time_ms(p.year, p.month - 1, p.day, 0, 0);
    }
    if bucket_ms == DAY_MS * 3.0 {
        let day_start = zone.time_ms(p.year, p.month - 1, p.day, 0, 0);
        let index = (day_start / DAY_MS).floor();
        return (index - (index % 3.0)) * DAY_MS;
    }
    if bucket_ms == WEEK_MS {
        let offset = (p.weekday + 6) % 7;
        return zone.time_ms(p.year, p.month - 1, p.day - offset, 0, 0);
    }
    if bucket_ms == MONTH_MS {
        return zone.time_ms(p.year, p.month - 1, 1, 0, 0);
    }
    (ms / bucket_ms).floor() * bucket_ms
}

fn is_local_width(bucket_ms: f64) -> bool {
    bucket_ms <= DAY_MS || bucket_ms == WEEK_MS || bucket_ms == MONTH_MS
}
