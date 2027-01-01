// SPDX-License-Identifier: GPL-2.0-or-later
//! The session length histogram. A session counts in the range it started in,
//! with its full length.

use pipette_i18n::Catalog;
use pipette_stats::format::{find_bucket_index, format_active_duration, format_share_percent, median};
use pipette_stats::js;
use pipette_stats::locale::{self, Locale};
use pipette_typing_analytics_db::SessionRow;
use serde::Serialize;

use crate::chart::{Tooltip, TooltipRow};
use crate::text::{tr, tr_with};
use crate::{EMPTY_STAT_VALUE, SummaryItem};

const MINUTE_MS: f64 = 60_000.0;
const HOUR_MS: f64 = 60.0 * MINUTE_MS;

/// Id, lower edge and exclusive upper edge of the bins.
const BINS: [(&str, f64, Option<f64>); 7] = [
    ("lt5Min", 0.0, Some(5.0 * MINUTE_MS)),
    ("5to15Min", 5.0 * MINUTE_MS, Some(15.0 * MINUTE_MS)),
    ("15to30Min", 15.0 * MINUTE_MS, Some(30.0 * MINUTE_MS)),
    ("30to60Min", 30.0 * MINUTE_MS, Some(60.0 * MINUTE_MS)),
    ("1to2Hours", HOUR_MS, Some(2.0 * HOUR_MS)),
    ("2to4Hours", 2.0 * HOUR_MS, Some(4.0 * HOUR_MS)),
    ("gtFourHours", 4.0 * HOUR_MS, None),
];

pub fn find_session_bin_index(duration_ms: f64) -> usize {
    find_bucket_index(&BINS, |bin| bin.2, duration_ms)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionBin {
    /// The last part of `analyze.activity.sessions.bin.*`.
    pub id: &'static str,
    pub from_ms: f64,
    pub to_ms: Option<f64>,
    pub count: f64,
    pub share: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub session_count: f64,
    pub total_duration_ms: f64,
    pub mean_duration_ms: Option<f64>,
    pub median_duration_ms: Option<f64>,
    pub longest_duration_ms: Option<f64>,
    pub shortest_duration_ms: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionHistogram {
    pub bins: Vec<SessionBin>,
    pub summary: SessionSummary,
}

pub fn build_session_histogram(rows: &[SessionRow]) -> SessionHistogram {
    let mut counts = [0u32; BINS.len()];
    let durations: Vec<f64> =
        rows.iter().map(|r| r.end_ms - r.start_ms).filter(|d| d.is_finite() && *d > 0.0).collect();
    let mut total_duration = 0.0;
    let mut longest: Option<f64> = None;
    let mut shortest: Option<f64> = None;
    for &d in &durations {
        total_duration += d;
        longest = Some(longest.map_or(d, |l| js::max(l, d)));
        shortest = Some(shortest.map_or(d, |s| js::min(s, d)));
        counts[find_session_bin_index(d)] += 1;
    }
    let total = durations.len() as f64;
    let bins = BINS
        .iter()
        .zip(counts)
        .map(|(&(id, from_ms, to_ms), count)| {
            let count = f64::from(count);
            SessionBin { id, from_ms, to_ms, count, share: if total > 0.0 { count / total } else { 0.0 } }
        })
        .collect();
    let summary = SessionSummary {
        session_count: total,
        total_duration_ms: total_duration,
        mean_duration_ms: (!durations.is_empty()).then(|| total_duration / total),
        median_duration_ms: median(&durations),
        longest_duration_ms: longest,
        shortest_duration_ms: shortest,
    };
    SessionHistogram { bins, summary }
}

pub fn session_items(locale: Locale, summary: &SessionSummary) -> Vec<SummaryItem> {
    let duration = |v: Option<f64>| v.map_or_else(|| EMPTY_STAT_VALUE.to_owned(), format_active_duration);
    vec![
        SummaryItem::new(
            "analyze.activity.sessions.summary.sessionCount",
            locale::number(locale, summary.session_count),
        ),
        SummaryItem::new(
            "analyze.activity.sessions.summary.totalDuration",
            format_active_duration(summary.total_duration_ms),
        ),
        SummaryItem::new(
            "analyze.activity.sessions.summary.meanDuration",
            duration(summary.mean_duration_ms),
        ),
        SummaryItem::new(
            "analyze.activity.sessions.summary.medianDuration",
            duration(summary.median_duration_ms),
        ),
        SummaryItem::new(
            "analyze.activity.sessions.summary.longestDuration",
            duration(summary.longest_duration_ms),
        ),
        SummaryItem::new(
            "analyze.activity.sessions.summary.shortestDuration",
            duration(summary.shortest_duration_ms),
        ),
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionBar {
    pub id: &'static str,
    pub label: String,
    pub count: f64,
    pub tooltip: Tooltip,
}

pub fn session_bars(catalog: &Catalog, locale: Locale, histogram: &SessionHistogram) -> Vec<SessionBar> {
    histogram
        .bins
        .iter()
        .map(|b| {
            let label = tr(catalog, &format!("analyze.activity.sessions.bin.{}", b.id));
            let value = tr_with(
                catalog,
                "analyze.activity.sessions.tooltipValue",
                [
                    ("count", locale::number(locale, b.count).into()),
                    ("share", format_share_percent(b.share).into()),
                ],
            );
            SessionBar {
                id: b.id,
                count: b.count,
                tooltip: Tooltip {
                    header: Some(label.clone()),
                    rows: vec![TooltipRow::new(tr(catalog, "analyze.activity.sessions.tooltipLabel"), value)],
                    footer: None,
                },
                label,
            }
        })
        .collect()
}
