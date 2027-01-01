// SPDX-License-Identifier: GPL-2.0-or-later
//! The summary figures of a list of results.

use indexmap::IndexMap;

use crate::js;
use crate::results::{TypingTestResult, config_key};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TypingTestStats {
    pub best_wpm: f64,
    pub avg_wpm: f64,
    /// Of the ten newest.
    pub last10_avg: f64,
    pub total_tests: usize,
    pub avg_accuracy: f64,
}

/// The figures of results listed newest first.
pub fn compute_stats(results: &[TypingTestResult]) -> TypingTestStats {
    let average = |rows: &[TypingTestResult], value: fn(&TypingTestResult) -> f64| {
        js::round(rows.iter().fold(0.0, |sum, r| sum + value(r)) / rows.len() as f64)
    };
    let Some(best_wpm) = results.iter().map(TypingTestResult::wpm).reduce(js::max) else {
        return TypingTestStats::default();
    };
    TypingTestStats {
        best_wpm,
        avg_wpm: average(results, TypingTestResult::wpm),
        last10_avg: average(results.get(..10).unwrap_or(results), TypingTestResult::wpm),
        total_tests: results.len(),
        avg_accuracy: average(results, TypingTestResult::accuracy),
    }
}

/// The best result of each condition, by `config_key`, in the order the
/// keys first appear.
pub fn personal_bests(results: &[TypingTestResult]) -> IndexMap<String, TypingTestResult> {
    let mut bests: IndexMap<String, TypingTestResult> = IndexMap::new();
    for result in results {
        let key = config_key(result);
        match bests.get_mut(&key) {
            Some(current) => {
                if result.wpm() > current.wpm() {
                    *current = result.clone();
                }
            }
            None => {
                bests.insert(key, result.clone());
            }
        }
    }
    bests
}
