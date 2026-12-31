// SPDX-License-Identifier: GPL-2.0-or-later
//! The observed rollover rate: the share of key pairs whose presses
//! overlapped, overall and over time.

use std::collections::HashMap;

use pipette_i18n::Catalog;
use pipette_stats::bucket::{HOUR_MS, snap_bucket_start_local};
use pipette_stats::format::{fmt_ms, format_percent_label, median};
use pipette_stats::{LocalZone, RangeMs, benchmarks, js};
use pipette_typing_analytics_db::{MinuteStatsRow, RolloverMinuteRow};
use serde::Serialize;

use crate::bucket::{limit_bucket_ms, time_key};
use crate::chart::{Axis, ReferenceLine, Tooltip, TooltipRow};
use crate::text::tr;
use crate::{EMPTY_STAT_VALUE, SummaryItem};

/// `oc / on` as a fraction, `None` when nothing was observed (`on` of 0 or
/// absent).
pub fn rollover_ratio(oc: f64, on: Option<f64>) -> Option<f64> {
    match on {
        Some(on) if on != 0.0 && !on.is_nan() => Some(oc / on),
        _ => None,
    }
}

pub fn overall_rollover_ratio(rows: &[RolloverMinuteRow]) -> Option<f64> {
    let (oc, on) = rows.iter().fold((0.0, 0.0), |(oc, on), r| (oc + r.oc, on + r.on));
    rollover_ratio(oc, Some(on))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RolloverBucket {
    pub bucket_start_ms: f64,
    /// `None` is a gap in the line, not 0%.
    pub ratio: Option<f64>,
}

/// The most probes of a range an hour apart, about eleven years.
const MAX_HOURLY_PROBES: f64 = 100_000.0;

/// Every bucket start in the range. The range is probed at most an hour
/// apart, so a month bucket is not skipped; a very long range, whose buckets
/// are days wide at least, is probed a sixteenth of a bucket apart.
fn bucket_starts(zone: &LocalZone, range: RangeMs, bucket_ms: f64) -> Vec<f64> {
    let hourly = js::min(bucket_ms, HOUR_MS);
    let span = range.to_ms - range.from_ms;
    let step = if span / hourly <= MAX_HOURLY_PROBES { hourly } else { bucket_ms / 16.0 };
    let mut starts = Vec::new();
    let mut last: Option<f64> = None;
    let mut ms = range.from_ms;
    while ms < range.to_ms {
        let start = snap_bucket_start_local(zone, ms, bucket_ms);
        // A time the local clock cannot express has no bucket.
        if start.is_finite() && last != Some(start) {
            starts.push(start);
            last = Some(start);
        }
        // A step below the spacing of the numbers this large would not move.
        let next = ms + step;
        if next <= ms {
            break;
        }
        ms = next;
    }
    starts
}

/// The ratio of each bucket of the range, `None` for one without a minute.
/// `bucket_ms` is widened as [`limit_bucket_ms`] says; none or less gives no
/// buckets, as does a range without finite ends.
pub fn bucket_rollover_minutes(
    zone: &LocalZone,
    rows: &[RolloverMinuteRow],
    range: RangeMs,
    bucket_ms: f64,
) -> Vec<RolloverBucket> {
    if bucket_ms <= 0.0 || !range.from_ms.is_finite() || !range.to_ms.is_finite() {
        return Vec::new();
    }
    let bucket_ms = limit_bucket_ms(range, bucket_ms);
    let mut sums: HashMap<i64, (f64, f64)> = HashMap::new();
    for r in rows {
        if !range.contains(r.minute_ts) {
            continue;
        }
        let entry = sums.entry(time_key(snap_bucket_start_local(zone, r.minute_ts, bucket_ms))).or_default();
        entry.0 += r.oc;
        entry.1 += r.on;
    }
    bucket_starts(zone, range, bucket_ms)
        .into_iter()
        .map(|start| {
            let ratio = sums.get(&time_key(start)).and_then(|&(oc, on)| rollover_ratio(oc, Some(on)));
            RolloverBucket { bucket_start_ms: start, ratio }
        })
        .collect()
}

/// How often the keyboard was polled while recording: the typical gap and
/// the worst one.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveSamplingPeriod {
    #[serde(rename = "medianP50Ms")]
    pub median_p50_ms: Option<f64>,
    #[serde(rename = "worstP95Ms")]
    pub worst_p95_ms: Option<f64>,
}

pub fn effective_sampling_period(rows: &[MinuteStatsRow]) -> EffectiveSamplingPeriod {
    let p50s: Vec<f64> = rows.iter().filter_map(|r| r.poll_p50_ms).filter(|v| v.is_finite()).collect();
    let worst = rows
        .iter()
        .filter_map(|r| r.poll_p95_ms)
        .filter(|v| v.is_finite())
        .fold(None, |worst: Option<f64>, v| Some(worst.map_or(v, |w| js::max(w, v))));
    EffectiveSamplingPeriod { median_p50_ms: median(&p50s), worst_p95_ms: worst }
}

/// `12.3%`, or a dash for a gap.
pub fn format_rollover_tooltip_value(percent: Option<f64>) -> String {
    match percent {
        Some(v) if v.is_finite() => format!("{}%", js::to_fixed(v, 1)),
        _ => EMPTY_STAT_VALUE.to_owned(),
    }
}

/// A point of the trend chart, in percent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RolloverPoint {
    pub bucket_start_ms: f64,
    pub ratio_percent: Option<f64>,
}

pub fn rollover_series(buckets: &[RolloverBucket]) -> Vec<RolloverPoint> {
    buckets
        .iter()
        .map(|b| RolloverPoint {
            bucket_start_ms: b.bucket_start_ms,
            ratio_percent: b.ratio.map(|r| r * 100.0),
        })
        .collect()
}

/// The percent axis of the trend chart.
pub fn rollover_axis(show_benchmark: bool) -> Axis {
    let mean = benchmarks::BENCHMARK_ROLLOVER_RATIO_PCT.mean;
    Axis::fixed(0.0, if show_benchmark { js::max(100.0, mean) } else { 100.0 })
}

pub fn rollover_reference_line(catalog: &Catalog) -> ReferenceLine {
    ReferenceLine::new(
        benchmarks::BENCHMARK_ROLLOVER_RATIO_PCT.mean,
        tr(catalog, "analyze.benchmark.referenceLineLabel"),
    )
}

pub fn rollover_point_tooltip(catalog: &Catalog, header: String, point: &RolloverPoint) -> Tooltip {
    Tooltip {
        header: Some(header),
        rows: vec![TooltipRow::new(
            tr(catalog, "analyze.rollover.chart.legend"),
            format_rollover_tooltip_value(point.ratio_percent),
        )],
        footer: None,
    }
}

/// The stat card; its description names the sampling period.
pub fn rollover_items(ratio: Option<f64>, period: &EffectiveSamplingPeriod) -> Vec<SummaryItem> {
    let mut item = SummaryItem::new("analyze.rollover.stat.title", format_percent_label(ratio))
        .description("analyze.rollover.stat.description");
    item.description_params =
        vec![("p50", fmt_ms(period.median_p50_ms)), ("p95", fmt_ms(period.worst_p95_ms))];
    vec![item]
}
