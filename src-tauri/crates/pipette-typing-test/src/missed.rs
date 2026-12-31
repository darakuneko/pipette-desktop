// SPDX-License-Identifier: GPL-2.0-or-later
//! What was typed for each mistake, from the keystroke log, and the order
//! mistakes are listed in.

use indexmap::IndexMap;
use pipette_js_json::{JsString, Object};

use crate::js;
use crate::results::TypingTestResult;
use crate::run_log::RunKeystrokeLog;

/// The most mistakes the chip line shows.
pub const MAX_MISTAKE_ENTRIES: usize = 12;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MissedCharDetail {
    /// How often each character was typed for this mistake key.
    pub typed_counts: Object,
    /// Verbatim input only: how often the word was submitted with the
    /// character still wrong.
    pub moved_on_count: f64,
}

/// The details by mistake key, in the order first seen.
pub type MissedDetails = IndexMap<JsString, MissedCharDetail>;

pub fn build_missed_details(log: &RunKeystrokeLog) -> MissedDetails {
    let mut details = MissedDetails::new();
    if log.char_correlation_unavailable == Some(true) {
        return details;
    }
    for word in &log.words {
        for k in &word.keystrokes {
            let (Some(false), Some(key), Some(typed)) = (k.correct, &k.mistake_key, &k.typed_char) else {
                continue;
            };
            let entry = details.entry(key.clone()).or_default();
            js::add_to(&mut entry.typed_counts, typed, 1.0);
        }
    }
    if log.romaji_input != Some(true) {
        for word in log.words.iter().filter(|w| !w.partial) {
            let typed = word.typed.utf16_units();
            for (i, unit) in word.display.utf16_units().into_iter().enumerate() {
                if typed.get(i) != Some(&unit) {
                    let key = JsString::from_utf16(vec![unit]);
                    details.entry(key).or_default().moved_on_count += 1.0;
                }
            }
        }
    }
    details
}

/// Sums the details of several runs.
pub fn merge_missed_details<'a>(runs: impl IntoIterator<Item = &'a MissedDetails>) -> MissedDetails {
    let mut merged = MissedDetails::new();
    for details in runs {
        for (key, detail) in details {
            let entry = merged.entry(key.clone()).or_default();
            for (typed, n) in js::number_entries(&detail.typed_counts) {
                js::add_to(&mut entry.typed_counts, typed, n);
            }
            entry.moved_on_count += detail.moved_on_count;
        }
    }
    merged
}

/// The mistakes of every result summed, synthetic keys included.
pub fn aggregate_mistake_totals(results: &[TypingTestResult]) -> Object {
    let mut totals = Object::new();
    for mistakes in results.iter().filter_map(TypingTestResult::mistakes) {
        for (key, count) in js::number_entries(mistakes) {
            js::add_to(&mut totals, key, count);
        }
    }
    totals
}

/// Mistakes by count, most first, ties by the key's collation order.
pub fn sorted_mistake_entries(mistakes: &Object) -> Vec<(JsString, f64)> {
    let mut entries: Vec<(JsString, f64)> =
        js::number_entries(mistakes).map(|(k, v)| (k.clone(), v)).collect();
    entries.sort_by(|(key_a, a), (key_b, b)| {
        js::cmp_numbers(*b, *a)
            .then_with(|| js::locale_compare(&key_a.to_string_lossy(), &key_b.to_string_lossy()))
    });
    entries
}

/// What was typed instead, most first.
pub fn typed_instead(detail: &MissedCharDetail) -> Vec<(JsString, f64)> {
    let mut entries: Vec<(JsString, f64)> =
        js::number_entries(&detail.typed_counts).map(|(k, v)| (k.clone(), v)).collect();
    entries.sort_by(|(_, a), (_, b)| js::cmp_numbers(*b, *a));
    entries
}

/// The parts of a mistake's bar in percent of the bar: moved on without a
/// correction, and corrected.
pub fn bar_fill_split(count: f64, detail: Option<&MissedCharDetail>) -> (f64, f64) {
    match detail {
        Some(detail) if count > 0.0 => {
            let moved_on = js::min(js::max(detail.moved_on_count, 0.0), count);
            let moved_on_pct = (moved_on / count) * 100.0;
            (moved_on_pct, 100.0 - moved_on_pct)
        }
        _ => (0.0, 100.0),
    }
}
