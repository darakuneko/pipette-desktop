// SPDX-License-Identifier: GPL-2.0-or-later
//! Comparing the running test with earlier results of the same condition.

use pipette_js_json::Value;

use crate::config::{Mode, TypingTestConfig, string_enum};
use crate::js;
use crate::kana_input::is_kana_input_active;
use crate::results::{TypingTestResult, config_key, derive_mode2};
use crate::romaji::input::is_romaji_input_active;
use crate::value::{self, ObjectBuilder};

string_enum!(BaselineKind {
    Off => "off",
    Previous => "previous",
    Best => "best",
    Average => "average",
    Pinned => "pinned",
});

/// The baseline chosen for a condition.
#[derive(Debug, Clone, PartialEq)]
pub struct ComparisonBaseline {
    pub kind: BaselineKind,
    /// The date of the chosen result when pinned.
    pub pinned_date: Option<String>,
}

impl Default for ComparisonBaseline {
    fn default() -> Self {
        Self { kind: BaselineKind::Previous, pinned_date: None }
    }
}

impl ComparisonBaseline {
    pub fn from_value(v: &Value) -> Option<Self> {
        let kind = value::get_str(v, "kind").and_then(BaselineKind::parse)?;
        let pinned_date = match value::get(v, "pinnedDate") {
            None | Some(Value::Null) => None,
            Some(date) => Some(date.as_str()?.to_owned()),
        };
        Some(Self { kind, pinned_date })
    }

    pub fn to_value(&self) -> Value {
        ObjectBuilder::new()
            .set("kind", self.kind.as_str())
            .opt("pinnedDate", self.pinned_date.as_deref())
            .build()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComparisonStats {
    pub wpm: f64,
    pub kpm: f64,
    pub accuracy: f64,
}

/// The condition a result was run under: the imported text, the sentence
/// pack with its pattern, or `config_key`.
pub fn result_condition_key(result: &TypingTestResult) -> String {
    match result.mode().unwrap_or("words") {
        mode @ ("fileImport" | "tatoeba") => format!("{mode}|{}", result.mode2_text()),
        _ => config_key(result),
    }
}

/// The condition of the current test, the key of its saved results.
/// `weak_spot_active` is whether the run samples toward weak tokens; without
/// a run to ask, the toggle stands in.
pub fn condition_key(config: &TypingTestConfig, language: &str, weak_spot_active: Option<bool>) -> String {
    let toggles = config.has_weak_spot_fields().then_some(config);
    let weak = weak_spot_active.unwrap_or_else(|| config.is_weak_spot_training_active());
    let mode = match config.mode {
        Mode::Words { .. } => "words",
        _ => config.mode.as_str(),
    };
    let object = ObjectBuilder::new()
        .set("mode", mode)
        .set("mode2", derive_mode2(config))
        .set("language", language)
        .opt("punctuation", toggles.map(|c| c.punctuation))
        .opt("numbers", toggles.map(|c| c.numbers))
        .opt("romajiInput", toggles.map(|c| is_romaji_input_active(c, language, None)))
        .opt("kanaInput", toggles.map(|c| is_kana_input_active(c, language, None)))
        .opt("weakSpotTrainingMode", toggles.map(|_| weak))
        .object();
    result_condition_key(&TypingTestResult(object))
}

/// The results of the current condition. With `before_ms`, only earlier
/// ones, so the running test is not compared with itself.
pub fn matching_results<'a>(
    pool: &'a [TypingTestResult],
    config: &TypingTestConfig,
    language: &str,
    before_ms: Option<f64>,
    weak_spot_active: Option<bool>,
) -> Vec<&'a TypingTestResult> {
    let key = condition_key(config, language, weak_spot_active);
    pool.iter()
        .filter(|r| {
            let too_late = before_ms.is_some_and(|before| r.date_ms().is_some_and(|t| t >= before));
            !too_late && result_condition_key(r) == key
        })
        .collect()
}

fn stats_of(r: &TypingTestResult) -> ComparisonStats {
    ComparisonStats { wpm: r.wpm(), kpm: r.kpm(), accuracy: r.accuracy() }
}

/// The figures to compare the run with, or `None` when off or nothing fits.
pub fn compute_comparison(
    pool: &[TypingTestResult],
    config: &TypingTestConfig,
    language: &str,
    baseline: &ComparisonBaseline,
    before_ms: Option<f64>,
    weak_spot_active: Option<bool>,
) -> Option<ComparisonStats> {
    match baseline.kind {
        BaselineKind::Off => return None,
        BaselineKind::Pinned => {
            let date = baseline.pinned_date.as_deref().filter(|d| !d.is_empty())?;
            return pool.iter().find(|r| r.date() == date).map(stats_of);
        }
        _ => {}
    }
    let matches = matching_results(pool, config, language, before_ms, weak_spot_active);
    let first = *matches.first()?;
    if baseline.kind == BaselineKind::Average {
        let n = matches.len() as f64;
        let mean = |value: fn(&TypingTestResult) -> f64| {
            js::round(matches.iter().fold(0.0, |sum, r| sum + value(r)) / n)
        };
        return Some(ComparisonStats {
            wpm: mean(TypingTestResult::wpm),
            kpm: mean(TypingTestResult::kpm),
            accuracy: mean(TypingTestResult::accuracy),
        });
    }
    let date = |r: &TypingTestResult| r.date_ms().unwrap_or(f64::NAN);
    let chosen = matches.iter().copied().fold(first, |a, b| {
        let better = if baseline.kind == BaselineKind::Best { b.wpm() > a.wpm() } else { date(b) > date(a) };
        if better { b } else { a }
    });
    Some(stats_of(chosen))
}
