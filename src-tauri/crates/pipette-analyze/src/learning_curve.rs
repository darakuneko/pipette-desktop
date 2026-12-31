// SPDX-License-Identifier: GPL-2.0-or-later
//! The ergonomic learning curve: the heatmap by week or month, scored on
//! finger load, hand balance and home row use. Each score is 0 to 1, 1 the
//! best. The weights are a heuristic, so read the curve as a trend, not an
//! absolute.

use indexmap::IndexMap;
use pipette_i18n::Catalog;
use pipette_layout::ergonomics::{ErgonomicsMeta, FINGER_LIST};
use pipette_stats::bucket::{MONTH_MS, WEEK_MS, snap_bucket_start_local};
use pipette_stats::locale::{self, Locale};
use pipette_stats::{LocalZone, RangeMs, js};
use pipette_typing_analytics_db::MatrixCellDailyRow;
use serde::Serialize;

use crate::bucket::{ByTime, time_key};
use crate::chart::{Axis, Tooltip, TooltipRow};
use crate::ergonomics::{FingerCounts, HandCounts, RowCounts};
use crate::filters::LearningPeriod;
use crate::text::{tr, tr_with};

/// The weights of finger load, hand balance and home row use in the overall
/// score.
pub const LEARNING_SCORE_WEIGHTS: (f64, f64, f64) = (0.35, 0.35, 0.30);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningCurveBucket {
    pub bucket_start_ms: f64,
    pub total_keystrokes: f64,
    pub finger_counts: FingerCounts,
    pub hand_counts: HandCounts,
    pub row_counts: RowCounts,
    pub unmapped_finger_keystrokes: f64,
    pub finger_load_deviation: f64,
    pub hand_balance: f64,
    pub home_row_stay: f64,
    pub overall: f64,
    /// Has the keystrokes to count toward the trend.
    pub qualified: bool,
}

fn clamp01(v: f64) -> f64 {
    if !v.is_finite() { 0.0 } else { v.clamp(0.0, 1.0) }
}

/// 1 for an even spread over the fingers, 0 for one finger alone.
fn finger_load_score(counts: &FingerCounts, total: f64) -> f64 {
    if total <= 0.0 {
        return 0.0;
    }
    let n = FINGER_LIST.len() as f64;
    let ideal = 1.0 / n;
    let sum = FINGER_LIST.iter().fold(0.0, |sum, &f| {
        let d = counts.get(f) / total - ideal;
        sum + d * d
    });
    let deviation = (sum / n).sqrt();
    let worst = ((((1.0 - ideal) * (1.0 - ideal)) + (n - 1.0) * (ideal * ideal)) / n).sqrt();
    if worst == 0.0 {
        return 1.0;
    }
    clamp01(1.0 - deviation / worst)
}

fn hand_balance_score(counts: &HandCounts) -> f64 {
    let total = counts.left + counts.right;
    if total <= 0.0 {
        return 0.0;
    }
    clamp01(1.0 - (counts.left / total - 0.5).abs() * 2.0)
}

#[derive(Default)]
struct Accumulator {
    start: f64,
    finger: FingerCounts,
    hand: HandCounts,
    row: RowCounts,
    unmapped: f64,
    total: f64,
}

/// The buckets of the range in order; keys without an estimate are left out,
/// and so is a bucket without a key. The rows are whole days, so the day the
/// range starts in counts however late in it the range starts.
pub fn build_learning_curve(
    zone: &LocalZone,
    rows: &[MatrixCellDailyRow],
    range: RangeMs,
    period: LearningPeriod,
    by_pos: &IndexMap<String, ErgonomicsMeta>,
    min_sample_keystrokes: f64,
) -> Vec<LearningCurveBucket> {
    let width = match period {
        LearningPeriod::Week => WEEK_MS,
        LearningPeriod::Month => MONTH_MS,
    };
    let days = RangeMs::new(zone.day_start_ms(range.from_ms), range.to_ms);
    let mut buckets: ByTime<Accumulator> = ByTime::new();
    for r in rows {
        if !days.contains(r.day_ms) || r.count.is_nan() || r.count <= 0.0 {
            continue;
        }
        let Some(meta) = by_pos.get(&pipette_layout::pos_key(r.row, r.col)) else { continue };
        let start = snap_bucket_start_local(zone, r.day_ms, width);
        let entry = buckets.entry(time_key(start)).or_default();
        entry.start = start;
        entry.total += r.count;
        match meta.finger {
            Some(finger) => entry.finger.add(finger, r.count),
            None => entry.unmapped += r.count,
        }
        if let Some(hand) = meta.hand {
            entry.hand.add(hand, r.count);
        }
        if let Some(row) = meta.row {
            entry.row.add(row, r.count);
        }
    }
    buckets
        .into_values()
        .map(|e| {
            let finger = finger_load_score(&e.finger, e.total);
            let hand = hand_balance_score(&e.hand);
            let home = if e.total <= 0.0 {
                0.0
            } else {
                clamp01(e.row.get(pipette_layout::ergonomics::RowCategory::Home) / e.total)
            };
            let (w_finger, w_hand, w_home) = LEARNING_SCORE_WEIGHTS;
            LearningCurveBucket {
                bucket_start_ms: e.start,
                total_keystrokes: e.total,
                finger_counts: e.finger,
                hand_counts: e.hand,
                row_counts: e.row,
                unmapped_finger_keystrokes: e.unmapped,
                finger_load_deviation: finger,
                hand_balance: hand,
                home_row_stay: home,
                overall: clamp01(finger * w_finger + hand * w_hand + home * w_home),
                qualified: e.total >= min_sample_keystrokes,
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningCurveTrend {
    pub latest: LearningCurveBucket,
    pub baseline_mean: f64,
    /// The latest overall score above the earlier mean.
    pub delta: f64,
    pub baseline_count: u32,
}

/// The latest qualified bucket against the mean of the earlier ones; `None`
/// with fewer than two.
pub fn summarize_learning_curve(buckets: &[LearningCurveBucket]) -> Option<LearningCurveTrend> {
    let qualified: Vec<&LearningCurveBucket> = buckets.iter().filter(|b| b.qualified).collect();
    let (&latest, earlier) = qualified.split_last()?;
    if earlier.is_empty() {
        return None;
    }
    let baseline_mean = earlier.iter().fold(0.0, |sum, b| sum + b.overall) / earlier.len() as f64;
    Some(LearningCurveTrend {
        latest: latest.clone(),
        baseline_mean,
        delta: latest.overall - baseline_mean,
        baseline_count: earlier.len() as u32,
    })
}

/// A score as `42%`.
pub fn format_score(v: f64) -> String {
    format!("{}%", js::number(js::round(v * 100.0)))
}

fn signed_score(v: f64) -> String {
    format!("{}{}", if v >= 0.0 { "+" } else { "" }, format_score(v))
}

/// `yyyy/MM` for months, `MM/dd` for weeks.
pub fn learning_axis_label(zone: &LocalZone, ms: f64, period: LearningPeriod) -> String {
    let Some(p) = zone.parts(ms) else { return "NaN/NaN".to_owned() };
    match period {
        LearningPeriod::Month => format!("{}/{:02}", p.year, p.month),
        LearningPeriod::Week => format!("{:02}/{:02}", p.month, p.day),
    }
}

/// The axes: the bucket starts and the scores from 0 to 1.
pub fn learning_axes(buckets: &[LearningCurveBucket]) -> Option<(Axis, Axis)> {
    let first = buckets.first()?.bucket_start_ms;
    let last = buckets.last()?.bucket_start_ms;
    Some((Axis::fixed(first, last), Axis::fixed(0.0, 1.0)))
}

pub fn learning_tooltip(
    catalog: &Catalog,
    locale: Locale,
    zone: &LocalZone,
    bucket: &LearningCurveBucket,
) -> Tooltip {
    let row = |score: &str, value: f64| {
        TooltipRow::new(
            tr(catalog, &format!("analyze.ergonomics.learning.score.{score}")),
            format_score(value),
        )
    };
    let mut footer = tr_with(
        catalog,
        "analyze.ergonomics.learning.totalKeystrokes",
        [("count", bucket.total_keystrokes.into())],
    );
    if !bucket.qualified {
        footer.push_str(" · ");
        footer.push_str(&tr(catalog, "analyze.ergonomics.learning.belowMinSample"));
    }
    Tooltip {
        header: Some(locale::date(locale, zone, bucket.bucket_start_ms)),
        rows: vec![
            row("overall", bucket.overall),
            row("fingerLoad", bucket.finger_load_deviation),
            row("handBalance", bucket.hand_balance),
            row("homeRowStay", bucket.home_row_stay),
        ],
        footer: Some(footer),
    }
}

/// A card under the curve; the label is translated already, as it can name a
/// count.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrendCard {
    pub label: String,
    pub value: String,
    pub delta: Option<String>,
}

pub fn learning_cards(catalog: &Catalog, buckets: &[LearningCurveBucket]) -> Vec<TrendCard> {
    let Some(latest) = buckets.last() else { return Vec::new() };
    let card = |label: String, value: String| TrendCard { label, value, delta: None };
    let mut cards = vec![card(
        tr(catalog, "analyze.ergonomics.learning.summary.latestOverall"),
        format_score(latest.overall),
    )];
    if let Some(trend) = summarize_learning_curve(buckets) {
        cards.push(TrendCard {
            label: tr_with(
                catalog,
                "analyze.ergonomics.learning.summary.delta",
                [("count", trend.baseline_count.into())],
            ),
            value: signed_score(trend.delta),
            delta: Some(tr_with(
                catalog,
                "analyze.ergonomics.learning.summary.baselineMean",
                [("value", format_score(trend.baseline_mean).into())],
            )),
        });
    }
    cards.push(card(
        tr(catalog, "analyze.ergonomics.learning.summary.bucketCount"),
        buckets.len().to_string(),
    ));
    cards.push(card(
        tr(catalog, "analyze.ergonomics.learning.summary.qualifiedCount"),
        buckets.iter().filter(|b| b.qualified).count().to_string(),
    ));
    cards
}
