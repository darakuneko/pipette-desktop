// SPDX-License-Identifier: GPL-2.0-or-later
//! The Backspace share laid over the WPM chart, a cheap stand-in for typing
//! errors.

use pipette_stats::bucket::snap_bucket_start_local;
use pipette_stats::{LocalZone, RangeMs};
use pipette_typing_analytics_db::{BksMinuteRow, MinuteStatsRow};
use serde::Serialize;

use crate::bucket::{ByTime, time_key};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BksRateBucket {
    pub bucket_start_ms: f64,
    pub total_chars: f64,
    pub backspace_chars: f64,
    /// Percent; `None` without a keystroke.
    pub bks_percent: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BksRateSummary {
    pub total_backspaces: f64,
    pub total_chars: f64,
    pub overall_bks_percent: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BksRate {
    pub buckets: Vec<BksRateBucket>,
    pub summary: BksRateSummary,
}

impl BksRate {
    /// The percent of each of `starts`, which ascend as the buckets do.
    pub(crate) fn percents_at(&self, starts: impl Iterator<Item = f64>) -> impl Iterator<Item = Option<f64>> {
        let mut rest = self.buckets.iter().peekable();
        starts.map(move |start| {
            while rest.next_if(|b| b.bucket_start_ms < start).is_some() {}
            rest.peek().filter(|b| b.bucket_start_ms == start).and_then(|b| b.bks_percent)
        })
    }
}

/// Backspaces and keystrokes in the buckets the WPM chart uses.
pub fn build_bks_rate_buckets(
    zone: &LocalZone,
    bks_rows: &[BksMinuteRow],
    minute_rows: &[MinuteStatsRow],
    range: RangeMs,
    bucket_ms: f64,
) -> BksRate {
    if bucket_ms <= 0.0 {
        return BksRate::default();
    }
    // Start, keystrokes, backspaces.
    let mut buckets: ByTime<(f64, f64, f64)> = ByTime::new();
    let mut summary = BksRateSummary::default();
    let mut bucket = |minute: f64, total: f64, backspaces: f64| {
        let start = snap_bucket_start_local(zone, minute, bucket_ms);
        let entry = buckets.entry(time_key(start)).or_insert((start, 0.0, 0.0));
        entry.1 += total;
        entry.2 += backspaces;
    };
    for row in minute_rows {
        if !range.contains(row.minute_ms) || row.keystrokes <= 0.0 {
            continue;
        }
        bucket(row.minute_ms, row.keystrokes, 0.0);
        summary.total_chars += row.keystrokes;
    }
    for row in bks_rows {
        if !range.contains(row.minute_ms) || row.backspace_count <= 0.0 {
            continue;
        }
        bucket(row.minute_ms, 0.0, row.backspace_count);
        summary.total_backspaces += row.backspace_count;
    }
    summary.overall_bks_percent =
        (summary.total_chars > 0.0).then(|| (summary.total_backspaces / summary.total_chars) * 100.0);
    let buckets = buckets
        .into_values()
        .map(|(start, total, backspaces)| BksRateBucket {
            bucket_start_ms: start,
            total_chars: total,
            backspace_chars: backspaces,
            bks_percent: (total > 0.0).then(|| (backspaces / total) * 100.0),
        })
        .collect();
    BksRate { buckets, summary }
}
