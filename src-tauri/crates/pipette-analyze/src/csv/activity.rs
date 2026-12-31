// SPDX-License-Identifier: GPL-2.0-or-later
//! The CSV of the summary, WPM, interval, duration, activity and by-app
//! categories.

use std::collections::HashMap;

use pipette_stats::duration_buckets::{DURATION_BUCKET_CENTERS_MS, DURATION_BUCKET_UPPER_BOUNDS_MS};
use pipette_stats::wpm::compute_wpm;
use pipette_stats::{LocalZone, RangeMs, js};
use pipette_typing_analytics::bigram_aggregate::DurationTotal;
use pipette_typing_analytics_db::{BksMinuteRow, DailySummary, MinuteStatsRow, NamedTotals, SessionRow};

use super::{CsvBundleEntry, entry, flag, number, one_decimal, optional, text};
use crate::activity::build_activity_grid;
use crate::bucket::{bucket_minute_stats, chosen_bucket_ms};
use crate::duration::sum_duration_totals;
use crate::error_proxy::build_bks_rate_buckets;
use crate::filters::{ActivityMetric, Granularity, IntervalViewMode, WpmViewMode};
use crate::interval::build_interval_histogram;
use crate::sessions::build_session_histogram;
use crate::streak::to_local_date;
use crate::wpm::build_hour_of_day_wpm;

fn iso(ms: f64) -> String {
    pipette_time::iso_8601_millis(ms as i64)
}

/// The days of the range with their totals.
pub fn build_summary_csv(zone: &LocalZone, daily: &[DailySummary], range: RangeMs) -> CsvBundleEntry {
    let from = to_local_date(zone, range.from_ms);
    let to = to_local_date(zone, range.to_ms);
    let rows: Vec<_> = daily
        .iter()
        .filter_map(|d| {
            let date = d.date.as_deref().filter(|date| *date >= from.as_str() && *date <= to.as_str())?;
            Some(vec![
                text(date),
                number(d.keystrokes),
                number(d.active_ms),
                number(one_decimal(compute_wpm(d.keystrokes, d.active_ms))),
            ])
        })
        .collect();
    entry("analyze-summary", &["date", "keystrokes", "active_ms", "wpm"], &rows)
}

pub struct WpmCsvInput<'a> {
    pub rows: &'a [MinuteStatsRow],
    pub bks_rows: &'a [BksMinuteRow],
    pub range: RangeMs,
    pub granularity: Granularity,
    pub view_mode: WpmViewMode,
    pub min_active_ms: f64,
}

pub fn build_wpm_csv(zone: &LocalZone, input: &WpmCsvInput<'_>) -> CsvBundleEntry {
    let WpmCsvInput { rows, range, min_active_ms, .. } = *input;
    if input.view_mode == WpmViewMode::TimeOfDay {
        let hours = build_hour_of_day_wpm(zone, rows, range, min_active_ms);
        let rows: Vec<_> = hours
            .bins
            .iter()
            .map(|b| {
                vec![
                    number(f64::from(b.hour)),
                    number(one_decimal(b.wpm)),
                    number(b.keystrokes),
                    number(b.active_ms),
                    flag(b.qualified),
                ]
            })
            .collect();
        return entry(
            "analyze-wpm-time-of-day",
            &["hour", "wpm", "keystrokes", "active_ms", "qualified"],
            &rows,
        );
    }
    let width = chosen_bucket_ms(range, input.granularity);
    let bks = build_bks_rate_buckets(zone, input.bks_rows, rows, range, width);
    let buckets = bucket_minute_stats(zone, rows, range, width);
    let shares = bks.percents_at(buckets.iter().map(|b| b.bucket_start_ms));
    let rows: Vec<_> = buckets
        .iter()
        .zip(shares)
        .map(|(b, share)| {
            vec![
                number(b.bucket_start_ms),
                text(&iso(b.bucket_start_ms)),
                number(one_decimal(compute_wpm(b.keystrokes, b.active_ms))),
                number(b.keystrokes),
                number(b.active_ms),
                optional(share.map(one_decimal)),
            ]
        })
        .collect();
    entry(
        "analyze-wpm",
        &["bucket_start_ms", "bucket_iso", "wpm", "keystrokes", "active_ms", "bks_percent"],
        &rows,
    )
}

/// `rows` are of this device alone in the distribution view
/// (`distribution_forces_own_device`).
pub fn build_interval_csv(
    zone: &LocalZone,
    rows: &[MinuteStatsRow],
    range: RangeMs,
    granularity: Granularity,
    view_mode: IntervalViewMode,
) -> CsvBundleEntry {
    if view_mode == IntervalViewMode::Distribution {
        let rows: Vec<_> = build_interval_histogram(rows, range)
            .bins
            .iter()
            .map(|b| vec![text(b.id), number(b.weight), number(b.share), text(b.band.as_str())])
            .collect();
        return entry("analyze-interval-distribution", &["bin_id", "weight", "share", "band"], &rows);
    }
    let width = chosen_bucket_ms(range, granularity);
    let rows: Vec<_> = bucket_minute_stats(zone, rows, range, width)
        .iter()
        .map(|b| {
            vec![
                number(b.bucket_start_ms),
                text(&iso(b.bucket_start_ms)),
                optional(b.interval_min_ms),
                optional(b.interval_p25_ms),
                optional(b.interval_p50_ms),
                optional(b.interval_p75_ms),
                optional(b.interval_max_ms),
            ]
        })
        .collect();
    entry(
        "analyze-interval",
        &["bucket_start_ms", "bucket_iso", "min_ms", "p25_ms", "p50_ms", "p75_ms", "max_ms"],
        &rows,
    )
}

/// Goes with the interval distribution; `cells` are of this device alone.
pub fn build_duration_distribution_csv(cells: &[DurationTotal]) -> CsvBundleEntry {
    let totals = sum_duration_totals(cells);
    let rows: Vec<_> = totals
        .hist
        .iter()
        .enumerate()
        .map(|(i, &count)| {
            let share =
                if totals.samples > 0.0 { js::round((count / totals.samples) * 1000.0) / 10.0 } else { 0.0 };
            vec![
                number(i as f64),
                number(DURATION_BUCKET_UPPER_BOUNDS_MS[i]),
                number(DURATION_BUCKET_CENTERS_MS[i]),
                number(count),
                number(share),
            ]
        })
        .collect();
    entry(
        "analyze-duration-distribution",
        &["bucket_id", "upper_bound_ms", "center_ms", "count", "share_percent"],
        &rows,
    )
}

/// `sessions` for the sessions metric, which has no app filter; `rows`
/// otherwise.
pub fn build_activity_csv(
    zone: &LocalZone,
    rows: &[MinuteStatsRow],
    sessions: &[SessionRow],
    range: RangeMs,
    metric: ActivityMetric,
    min_active_ms: f64,
) -> CsvBundleEntry {
    if metric == ActivityMetric::Sessions {
        let rows: Vec<_> = build_session_histogram(sessions)
            .bins
            .iter()
            .map(|b| vec![text(b.id), number(b.count), number(b.share)])
            .collect();
        return entry("analyze-activity-sessions", &["bin_id", "count", "share"], &rows);
    }
    let rows: Vec<_> = build_activity_grid(zone, rows, range, min_active_ms)
        .cells
        .iter()
        .map(|c| {
            vec![
                number(f64::from(c.dow)),
                number(f64::from(c.hour)),
                number(c.keystrokes),
                number(c.active_ms),
                number(c.wpm),
                flag(c.qualified),
            ]
        })
        .collect();
    let slug =
        if metric == ActivityMetric::Wpm { "analyze-activity-wpm" } else { "analyze-activity-keystrokes" };
    entry(slug, &["dow", "hour", "keystrokes", "active_ms", "wpm", "qualified"], &rows)
}

pub fn build_by_app_csv(usage: &[NamedTotals], wpm_rows: &[NamedTotals]) -> CsvBundleEntry {
    let speeds: HashMap<&str, f64> =
        wpm_rows.iter().map(|r| (r.name.as_str(), compute_wpm(r.keystrokes, r.active_ms))).collect();
    let total = usage.iter().fold(0.0, |sum, r| sum + r.keystrokes);
    let mut sorted: Vec<&NamedTotals> = usage.iter().collect();
    sorted.sort_by(|a, b| js::compare(b.keystrokes, a.keystrokes));
    let rows: Vec<_> = sorted
        .into_iter()
        .map(|r| {
            let share = if total > 0.0 { js::round(r.keystrokes / total * 1000.0) / 10.0 } else { 0.0 };
            vec![
                text(&r.name),
                number(r.keystrokes),
                number(r.active_ms),
                number(share),
                optional(speeds.get(r.name.as_str()).copied().map(one_decimal)),
            ]
        })
        .collect();
    entry("analyze-by-app", &["app_name", "keystrokes", "active_ms", "share_percent", "wpm"], &rows)
}
