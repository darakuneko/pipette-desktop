// SPDX-License-Identifier: GPL-2.0-or-later
//! The pairs the bigram query answers and the histogram sums made of them.

use pipette_js_json::Value;
use pipette_typing_analytics::bigram_aggregate::{avg_iki_from_hist, percentile_from_hist};
use pipette_typing_analytics_db::HIST_BUCKETS;
use serde::Serialize;

/// The pairs a view asks for, so that one query serves every part of it.
pub const ALL_PAIRS_LIMIT: f64 = 5000.0;

/// An interval histogram.
pub type Hist = [f64; HIST_BUCKETS];

/// `TypingBigramTopEntry`: one n-gram of the queried range.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BigramEntry {
    /// The keycodes joined by `_`.
    pub ngram_id: String,
    pub count: f64,
    pub hist: Hist,
    pub avg_iki: Option<f64>,
    pub sd: Option<f64>,
    /// Pairs whose overlap was observed, and of how many; pairs only.
    pub overlap_count: Option<f64>,
    pub overlap_n: Option<f64>,
}

impl BigramEntry {
    /// An entry of the query's answer (`rank_by_count`); `None` for a value
    /// without an id.
    pub fn from_value(value: &Value) -> Option<Self> {
        let o = value.as_object()?;
        let number = |key: &str| match o.get(key) {
            Some(Value::Number(n)) => Some(*n),
            _ => None,
        };
        let mut hist = [0.0; HIST_BUCKETS];
        if let Some(Value::Array(items)) = o.get("hist") {
            for (slot, item) in hist.iter_mut().zip(items) {
                if let Value::Number(n) = item {
                    *slot = *n;
                }
            }
        }
        Some(Self {
            ngram_id: o.get("ngramId")?.as_str()?.to_owned(),
            count: number("count").unwrap_or(0.0),
            hist,
            avg_iki: number("avgIki"),
            sd: number("sd"),
            overlap_count: number("overlapCount"),
            overlap_n: number("overlapN"),
        })
    }

    /// The observed rollover rate of this pair, `None` when not observed.
    pub fn rollover_ratio(&self) -> Option<f64> {
        crate::rollover::rollover_ratio(self.overlap_count?, self.overlap_n)
    }

    pub fn p95(&self) -> Option<f64> {
        percentile_from_hist(&self.hist, 0.95)
    }
}

/// `Number(text)` for the decimal forms ids hold.
fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0.0);
    }
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn code(text: &str) -> Option<i64> {
    number(text).filter(|n| n.fract() == 0.0).map(|n| n as i64)
}

/// The two keycodes of a pair id.
pub fn parse_bigram_id(ngram_id: &str) -> Option<(i64, i64)> {
    let mut parts = ngram_id.split('_');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(prev), Some(curr), None) => Some((code(prev)?, code(curr)?)),
        _ => None,
    }
}

/// The codes of a pair or triple id; no part may be empty.
pub fn parse_ngram_codes(ngram_id: &str) -> Option<Vec<i64>> {
    let parts: Vec<&str> = ngram_id.split('_').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    parts.into_iter().map(code).collect()
}

/// A count and the histogram it sums.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct HistTotal {
    pub count: f64,
    pub hist: Hist,
}

impl HistTotal {
    pub fn add(&mut self, count: f64, hist: &Hist) {
        self.count += count;
        fold_hist(&mut self.hist, hist);
    }
}

pub fn fold_hist(into: &mut Hist, from: &Hist) {
    for (total, &count) in into.iter_mut().zip(from) {
        *total += count;
    }
}

/// The average interval when there is data at or above `min_ms` (0 keeps
/// everything).
pub fn avg_iki_at_or_above_threshold(hist: &Hist, min_ms: f64) -> Option<f64> {
    let average = avg_iki_from_hist(hist)?;
    (!(min_ms > 0.0 && average < min_ms)).then_some(average)
}
