// SPDX-License-Identifier: GPL-2.0-or-later
//! The tapping term advisor: whether the keyboard's TAPPING_TERM suits the
//! measured keypress durations of its tap-hold keys (layer-tap, mod-tap and
//! swap-hands-tap).
//!
//! The duration histogram records how long a key was held whatever it was
//! taken for, so splitting it at the current term is well defined: buckets
//! below the term are taps, above it holds, and the one bucket the term
//! falls in cannot be told apart. The recorded tap and hold counts were
//! made under whatever term was set at the time, so they are shown only as
//! context. Percentiles are bucket ranges, and every floor and share is
//! taken of the tap side, so that many holds cannot make thin tap data look
//! sure.

use std::collections::HashSet;

use pipette_i18n::Catalog;
use pipette_keycodes::KeycodeTable;
use pipette_stats::duration_buckets::{
    DURATION_BUCKET_SYNTHETIC_TOP_UPPER_MS, DURATION_BUCKET_UPPER_BOUNDS_MS, duration_bucket_lower_bound_ms,
};
use pipette_stats::format::fmt_ms;
use pipette_stats::js;
use pipette_stats::locale::{self, Locale};
use pipette_typing_analytics::bigram_aggregate::DurationTotal;
use pipette_typing_analytics_db::MatrixCellRow;
use serde::Serialize;

use crate::duration::DurationTotals;
use crate::heatmap::cell_key;
use crate::snapshot::KeymapSnapshot;
use crate::text::{tr, tr_with};
use crate::{EMPTY_STAT_VALUE, SummaryItem};

fn is_tap_hold(table: &KeycodeTable, qmk_id: &str) -> bool {
    if qmk_id.is_empty() {
        return false;
    }
    let code = table.deserialize(qmk_id);
    table.is_lt_keycode(code) || table.is_mod_tap_keycode(code) || table.is_sht_keycode(code)
}

/// The `layer:row,col` of every tap-hold key of the snapshot.
pub fn tap_hold_position_keys(table: &KeycodeTable, snapshot: &KeymapSnapshot) -> HashSet<String> {
    let table = snapshot.table(table);
    let mut out = HashSet::new();
    for (layer, rows) in snapshot.keymap.iter().enumerate() {
        for (r, row) in rows.iter().enumerate() {
            for (c, qmk_id) in row.iter().enumerate() {
                if is_tap_hold(&table, qmk_id) {
                    out.insert(cell_key(layer as f64, &pipette_layout::pos_key(r as f64, c as f64)));
                }
            }
        }
    }
    out
}

pub fn select_tap_hold_duration_cells<'a>(
    keys: &HashSet<String>,
    cells: &'a [DurationTotal],
) -> Vec<&'a DurationTotal> {
    cells
        .iter()
        .filter(|c| keys.contains(&cell_key(c.layer, &pipette_layout::pos_key(c.row, c.col))))
        .collect()
}

pub fn select_tap_hold_matrix_cells<'a>(
    keys: &HashSet<String>,
    cells: &'a [MatrixCellRow],
) -> Vec<&'a MatrixCellRow> {
    cells
        .iter()
        .filter(|c| keys.contains(&cell_key(c.layer, &pipette_layout::pos_key(c.row, c.col))))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TappingTermVerdict {
    Unknown,
    Ok,
    CanLower,
    NearTerm,
}

impl TappingTermVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Ok => "ok",
            Self::CanLower => "canLower",
            Self::NearTerm => "nearTerm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TappingTermUnknownReason {
    InsufficientSamples,
    NoTapMass,
    BucketResolution,
}

impl TappingTermUnknownReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InsufficientSamples => "insufficientSamples",
            Self::NoTapMass => "noTapMass",
            Self::BucketResolution => "bucketResolution",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PercentileRangeMs {
    pub lo: f64,
    pub hi: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TappingTermAdvice {
    pub verdict: TappingTermVerdict,
    /// Set exactly when the verdict is unknown.
    pub unknown_reason: Option<TappingTermUnknownReason>,
    /// 95th percentile of the tap side.
    #[serde(rename = "tapP95Range")]
    pub tap_p95_range: Option<PercentileRangeMs>,
    /// 5th percentile of the hold side.
    #[serde(rename = "holdP5Range")]
    pub hold_p5_range: Option<PercentileRangeMs>,
    pub current_ms: f64,
    /// A candidate term, only for `CanLower`.
    pub suggested_ms: Option<f64>,
}

/// The tap side samples below which nothing is said.
pub const TAPPING_TERM_MIN_SAMPLES: f64 = 200.0;
const MARGIN_MS: f64 = 30.0;
const NEAR_TERM_SHARE: f64 = 0.05;
const CLEAN_GAP_SHARE: f64 = 0.01;
const SUGGESTION_ROUND_MS: f64 = 5.0;

const BUCKET_COUNT: usize = DURATION_BUCKET_UPPER_BOUNDS_MS.len();

/// The first bucket not fully below the term, and the bucket the term falls
/// in, if it does not fall on an edge.
fn split_at_term(current_ms: f64) -> (usize, Option<usize>) {
    for (i, &upper) in DURATION_BUCKET_UPPER_BOUNDS_MS.iter().enumerate() {
        if upper <= current_ms {
            continue;
        }
        let straddles = duration_bucket_lower_bound_ms(i) < current_ms;
        return (i, straddles.then_some(i));
    }
    (BUCKET_COUNT, None)
}

fn sum_range(hist: &[f64], start: usize, end: usize) -> f64 {
    (start..end).fold(0.0, |total, i| total + hist.get(i).copied().unwrap_or(0.0))
}

/// The bucket a percentile of the buckets `start..end` falls in, `None`
/// without mass.
fn percentile_in_range(
    hist: &[f64],
    start: usize,
    end: usize,
    fraction: f64,
) -> Option<(PercentileRangeMs, usize)> {
    let total = sum_range(hist, start, end);
    if total <= 0.0 {
        return None;
    }
    let target = fraction * total;
    let mut cumulative = 0.0;
    let index = (start..end - 1)
        .find(|&i| {
            cumulative += hist.get(i).copied().unwrap_or(0.0);
            cumulative >= target
        })
        .unwrap_or(end - 1);
    let upper = DURATION_BUCKET_UPPER_BOUNDS_MS[index];
    let hi = if upper.is_finite() { upper } else { DURATION_BUCKET_SYNTHETIC_TOP_UPPER_MS };
    Some((PercentileRangeMs { lo: duration_bucket_lower_bound_ms(index), hi }, index))
}

/// `value`, or the largest multiple of `step` strictly below the bound.
pub fn clamp_below_strict(value: f64, bound_exclusive: f64, step: f64) -> f64 {
    if value < bound_exclusive {
        return value;
    }
    let floored = (bound_exclusive / step).floor() * step;
    if floored < bound_exclusive { floored } else { floored - step }
}

/// Diagnoses the term `current_ms` against the histogram of the tap-hold
/// keys' durations.
pub fn analyze_tapping_term(hist: &[f64], current_ms: f64) -> TappingTermAdvice {
    let (first_at_or_above, straddle) = split_at_term(current_ms);
    let hold_start = first_at_or_above + usize::from(straddle.is_some());
    let below_mass = sum_range(hist, 0, first_at_or_above);
    let straddle_mass = straddle.and_then(|i| hist.get(i).copied()).unwrap_or(0.0);
    let tap_side_mass = below_mass + straddle_mass;

    let mut advice = TappingTermAdvice {
        verdict: TappingTermVerdict::Unknown,
        unknown_reason: Some(TappingTermUnknownReason::InsufficientSamples),
        tap_p95_range: None,
        hold_p5_range: None,
        current_ms,
        suggested_ms: None,
    };
    if tap_side_mass < TAPPING_TERM_MIN_SAMPLES {
        return advice;
    }
    let tap_p95 = percentile_in_range(hist, 0, first_at_or_above, 0.95);
    advice.hold_p5_range = percentile_in_range(hist, hold_start, BUCKET_COUNT, 0.05).map(|(range, _)| range);
    let Some((tap_range, tap_index)) = tap_p95 else {
        advice.unknown_reason = Some(TappingTermUnknownReason::NoTapMass);
        return advice;
    };
    advice.tap_p95_range = Some(tap_range);
    advice.unknown_reason = None;
    let done = |mut advice: TappingTermAdvice, verdict| {
        advice.verdict = verdict;
        advice
    };

    if straddle_mass / tap_side_mass >= NEAR_TERM_SHARE {
        return done(advice, TappingTermVerdict::NearTerm);
    }
    let threshold = current_ms - MARGIN_MS;
    if tap_range.hi > threshold {
        if tap_range.lo >= threshold {
            return done(advice, TappingTermVerdict::NearTerm);
        }
        advice.unknown_reason = Some(TappingTermUnknownReason::BucketResolution);
        return advice;
    }
    // The gap between the taps and the term must be close to empty, or a
    // lower term would cut off the taps in it.
    let gap_mass = (tap_index + 1..first_at_or_above)
        .fold(straddle_mass, |gap, i| gap + hist.get(i).copied().unwrap_or(0.0));
    if gap_mass / tap_side_mass < CLEAN_GAP_SHARE {
        let raw = tap_range.hi + MARGIN_MS;
        let rounded = js::round(raw / SUGGESTION_ROUND_MS) * SUGGESTION_ROUND_MS;
        let suggested = clamp_below_strict(rounded, current_ms, SUGGESTION_ROUND_MS);
        let preserves_margin = suggested >= tap_range.hi + MARGIN_MS;
        let hold_ok = advice.hold_p5_range.is_none_or(|hold| hold.lo - suggested >= MARGIN_MS);
        if preserves_margin && hold_ok {
            advice.suggested_ms = Some(suggested);
            return done(advice, TappingTermVerdict::CanLower);
        }
    }
    done(advice, TappingTermVerdict::Ok)
}

/// The TAPPING_TERM of the connected keyboard, or the QMK default when it
/// does not report one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConnectedTappingTerm {
    pub term_ms: f64,
    pub reported: bool,
}

/// The card's content once there is a diagnosis.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TappingTermCard {
    pub items: Vec<SummaryItem>,
    pub verdict: String,
    /// Where to change the term, or that it is an assumption.
    pub note: String,
}

fn format_ms_range(range: PercentileRangeMs) -> String {
    format!("{}–{} ms", js::number(js::round(range.lo)), js::number(js::round(range.hi)))
}

/// `tap_count` and `hold_count` are the recorded presses of the tap-hold
/// cells.
pub fn tapping_term_card(
    catalog: &Catalog,
    locale: Locale,
    term: ConnectedTappingTerm,
    advice: &TappingTermAdvice,
    totals: &DurationTotals,
    tap_count: f64,
    hold_count: f64,
) -> TappingTermCard {
    let items = vec![
        SummaryItem::new(
            if term.reported {
                "analyze.tappingTerm.stat.current"
            } else {
                "analyze.tappingTerm.stat.assumed"
            },
            fmt_ms(Some(term.term_ms)),
        ),
        SummaryItem::new(
            "analyze.tappingTerm.stat.tapP95",
            advice.tap_p95_range.map_or_else(|| EMPTY_STAT_VALUE.to_owned(), format_ms_range),
        )
        .description("analyze.tappingTerm.stat.tapP95Desc"),
        SummaryItem::new("analyze.tappingTerm.stat.samples", locale::number(locale, totals.samples)),
        SummaryItem::new(
            "analyze.tappingTerm.stat.recordedCounts",
            format!("{} / {}", locale::number(locale, tap_count), locale::number(locale, hold_count)),
        )
        .description("analyze.tappingTerm.recordedCountsDescription"),
    ];
    let verdict = match advice.unknown_reason {
        Some(reason) => tr(catalog, &format!("analyze.tappingTerm.verdict.unknown.{}", reason.as_str())),
        None => {
            let key = format!("analyze.tappingTerm.verdict.{}", advice.verdict.as_str());
            match advice.suggested_ms {
                Some(value) => tr_with(catalog, &key, [("value", value.into())]),
                None => tr(catalog, &key),
            }
        }
    };
    let note = if term.reported {
        tr_with(
            catalog,
            "analyze.tappingTerm.reportedHint",
            [
                ("tab", tr(catalog, "keycodes.tapDance").into()),
                ("button", tr(catalog, "editor.keymap.tapHoldLabel").into()),
            ],
        )
    } else {
        tr_with(catalog, "analyze.tappingTerm.unreportedNotice", [("default", term.term_ms.into())])
    };
    TappingTermCard { items, verdict, note }
}
