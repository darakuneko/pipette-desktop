// SPDX-License-Identifier: GPL-2.0-or-later
//! Minute rows grouped into the trend charts' buckets.

use std::collections::BTreeMap;

use pipette_stats::bucket::{GRANULARITIES, MINUTE_MS, MONTH_MS, snap_bucket_start_local};
use pipette_stats::{LocalZone, RangeMs, js};
use pipette_typing_analytics_db::MinuteStatsRow;
use serde::Serialize;

use crate::filters::Granularity;

/// Bucket starts in order. They are local times as milliseconds, so the key
/// is the time's bits.
pub(crate) type ByTime<T> = BTreeMap<i64, T>;

pub(crate) fn time_key(ms: f64) -> i64 {
    ms as i64
}

/// The points a chart aims for.
pub const TARGET_POINTS: f64 = 40.0;

/// About the most points a series of a chart holds.
pub const MAX_SERIES_POINTS: f64 = 5000.0;

/// The chosen granularity, or the one closest to forty points; never under a
/// minute. The CSV files are grouped by this width.
pub fn chosen_bucket_ms(range: RangeMs, granularity: Granularity) -> f64 {
    let width = match granularity {
        Granularity::Ms(ms) => ms,
        Granularity::Auto => pipette_stats::bucket::pick_bucket_ms(range.from_ms, range.to_ms, TARGET_POINTS),
    };
    width.max(MINUTE_MS)
}

/// `width`, at least a minute, and widened where the range would hold more
/// than [`MAX_SERIES_POINTS`] of it.
pub fn limit_bucket_ms(range: RangeMs, width: f64) -> f64 {
    // `max` also reads a NaN width as a minute.
    let width = width.max(MINUTE_MS);
    let needed = (range.to_ms - range.from_ms) / MAX_SERIES_POINTS;
    if needed.is_nan() || needed <= width {
        return width;
    }
    GRANULARITIES
        .iter()
        .copied()
        .find(|&g| g >= needed)
        .unwrap_or_else(|| (needed / MONTH_MS).ceil() * MONTH_MS)
}

/// The bucket width of a chart over `range`.
pub fn bucket_width_ms(range: RangeMs, granularity: Granularity) -> f64 {
    limit_bucket_ms(range, chosen_bucket_ms(range, granularity))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BucketedMinuteStats {
    pub bucket_start_ms: f64,
    pub keystrokes: f64,
    pub active_ms: f64,
    pub interval_min_ms: Option<f64>,
    pub interval_p25_ms: Option<f64>,
    pub interval_p50_ms: Option<f64>,
    pub interval_p75_ms: Option<f64>,
    pub interval_max_ms: Option<f64>,
}

#[derive(Default)]
struct Accumulator {
    start: f64,
    keystrokes: f64,
    active_ms: f64,
    min: Option<f64>,
    max: Option<f64>,
    /// Sum and count of the quartiles.
    p25: (f64, u32),
    p50: (f64, u32),
    p75: (f64, u32),
}

fn add(into: &mut (f64, u32), value: Option<f64>) {
    if let Some(value) = value {
        into.0 += value;
        into.1 += 1;
    }
}

fn mean((sum, count): (f64, u32)) -> Option<f64> {
    (count > 0).then(|| sum / f64::from(count))
}

pub(crate) fn fold(into: &mut Option<f64>, value: Option<f64>, pick: fn(f64, f64) -> f64) {
    if let Some(value) = value {
        *into = Some(into.map_or(value, |have| pick(have, value)));
    }
}

/// Minute rows in local-time buckets: quartiles are their unweighted mean,
/// min and max the envelope, keystrokes and active time sums. A bucket
/// without a row is left out.
pub fn bucket_minute_stats(
    zone: &LocalZone,
    rows: &[MinuteStatsRow],
    range: RangeMs,
    bucket_ms: f64,
) -> Vec<BucketedMinuteStats> {
    if bucket_ms <= 0.0 {
        return Vec::new();
    }
    let mut buckets: ByTime<Accumulator> = ByTime::new();
    for row in rows {
        if !range.contains(row.minute_ms) {
            continue;
        }
        let start = snap_bucket_start_local(zone, row.minute_ms, bucket_ms);
        let entry = buckets.entry(time_key(start)).or_default();
        entry.start = start;
        entry.keystrokes += row.keystrokes;
        entry.active_ms += row.active_ms;
        fold(&mut entry.min, row.interval_min_ms, js::min);
        fold(&mut entry.max, row.interval_max_ms, js::max);
        add(&mut entry.p25, row.interval_p25_ms);
        add(&mut entry.p50, row.interval_p50_ms);
        add(&mut entry.p75, row.interval_p75_ms);
    }
    buckets
        .into_values()
        .map(|e| BucketedMinuteStats {
            bucket_start_ms: e.start,
            keystrokes: e.keystrokes,
            active_ms: e.active_ms,
            interval_min_ms: e.min,
            interval_max_ms: e.max,
            interval_p25_ms: mean(e.p25),
            interval_p50_ms: mean(e.p50),
            interval_p75_ms: mean(e.p75),
        })
        .collect()
}
