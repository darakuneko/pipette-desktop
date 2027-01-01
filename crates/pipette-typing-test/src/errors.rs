// SPDX-License-Identifier: GPL-2.0-or-later
//! Substitutions, omissions and insertions of the submitted words, by a
//! unit cost Levenshtein alignment over code points.
//!
//! Alignments of equal cost can split into the classes differently, so the
//! backtrace always prefers a match or substitution, then an omission, then
//! an insertion.

use pipette_js_json::JsString;
use pipette_stats::results as shared;

pub use pipette_stats::results::ErrorClassCounts;

use crate::js::{self, code_points};
use crate::results::TypingTestResult;
use crate::run_state::WordResult;

/// A word pair whose table would be larger is not classified.
const MAX_DP_CELLS: usize = 250_000;

fn add(total: &mut ErrorClassCounts, other: ErrorClassCounts) {
    total.substitutions += other.substitutions;
    total.omissions += other.omissions;
    total.insertions += other.insertions;
    total.target_chars += other.target_chars;
}

pub fn classify_errors(target: &JsString, typed: &JsString) -> ErrorClassCounts {
    let t = code_points(target);
    let p = code_points(typed);
    let (m, n) = (t.len(), p.len());
    if m.saturating_mul(n) > MAX_DP_CELLS {
        return ErrorClassCounts::default();
    }
    // The distance between t[..i] and p[..j] is at i * width + j.
    let width = n + 1;
    let mut dp = vec![0u32; (m + 1) * width];
    let at = |dp: &[u32], i: usize, j: usize| dp.get(i * width + j).copied().unwrap_or(u32::MAX);
    let diagonal =
        |dp: &[u32], i: usize, j: usize| at(dp, i - 1, j - 1) + u32::from(t.get(i - 1) != p.get(j - 1));
    for i in 0..=m {
        for j in 0..=n {
            let cost = if i == 0 {
                j as u32
            } else if j == 0 {
                i as u32
            } else {
                diagonal(&dp, i, j).min(at(&dp, i - 1, j) + 1).min(at(&dp, i, j - 1) + 1)
            };
            if let Some(cell) = dp.get_mut(i * width + j) {
                *cell = cost;
            }
        }
    }

    let mut counts = ErrorClassCounts { target_chars: m as f64, ..ErrorClassCounts::default() };
    let (mut i, mut j) = (m, n);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && diagonal(&dp, i, j) == at(&dp, i, j) {
            if t.get(i - 1) != p.get(j - 1) {
                counts.substitutions += 1.0;
            }
            i -= 1;
            j -= 1;
        } else if i > 0 && at(&dp, i - 1, j) + 1 == at(&dp, i, j) {
            counts.omissions += 1.0;
            i -= 1;
        } else {
            counts.insertions += 1.0;
            j -= 1;
        }
    }
    counts
}

/// The counts of a run over its submitted words.
pub fn classify_word_results(results: &[WordResult]) -> ErrorClassCounts {
    let mut total = ErrorClassCounts::default();
    for result in results {
        add(&mut total, classify_errors(&result.word, &result.typed));
    }
    total
}

/// The counts of a saved result, when it has all four.
pub fn error_class_group(result: &TypingTestResult) -> Option<ErrorClassCounts> {
    let get = |key| result.get(key).and_then(js::as_number);
    shared::error_class_group(&shared::TypingTestResult {
        error_substitutions: get("errorSubstitutions"),
        error_omissions: get("errorOmissions"),
        error_insertions: get("errorInsertions"),
        error_target_chars: get("errorTargetChars"),
        ..shared::TypingTestResult::default()
    })
}

/// The character weighted sum over the results that have counts.
pub fn sum_error_class_groups(results: &[TypingTestResult]) -> Option<ErrorClassCounts> {
    let mut total = ErrorClassCounts::default();
    for group in results.iter().filter_map(error_class_group) {
        add(&mut total, group);
    }
    (total.target_chars > 0.0).then_some(total)
}
