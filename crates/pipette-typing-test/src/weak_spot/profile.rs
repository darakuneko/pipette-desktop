// SPDX-License-Identifier: GPL-2.0-or-later
//! Which tokens the saved history says are weak for a language and input
//! method: often missed, or slow or stalling in the saved run logs.

use std::collections::HashMap;

use indexmap::{IndexMap, IndexSet};
use pipette_js_json::{JsString, Object, Value};

use crate::config::{DecayHalfLife, MissWindow, TypingTestConfig};
use crate::js;
use crate::kana_input::is_kana_input_active;
use crate::results::TypingTestResult;
use crate::romaji::input::is_romaji_input_active;
use crate::run_log::RunKeystrokeLog;
use crate::weak_spot::scoring::{compute_token_timing_stats, evaluate_token_weakness, median};
use crate::weak_spot::settings::{DetectionSettings, detection_settings_key, resolve_weak_spot_settings};
use crate::weak_spot::timing::{extract_token_intervals, merge_token_intervals};
use crate::words::weighting::{WeakSpotBiasProfile, WeakSpotInputMethod};

const MS_PER_DAY: f64 = 86_400_000.0;
const MAX_CACHED_PROFILES: usize = 8;

/// The saved run logs by run id.
pub type RunLogs = HashMap<String, RunKeystrokeLog>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MistakeProfile {
    /// The score of each weak token.
    pub weights: Object,
    pub weak_token_count: usize,
    /// The three highest scores.
    pub top_weak_tokens: Vec<JsString>,
}

/// Where a run gets the profile of its scope. `None`: the history is not
/// loaded, so nothing is known.
pub(crate) trait MistakeProfiles {
    fn mistake_profile(
        &mut self,
        language: &str,
        input_method: WeakSpotInputMethod,
        settings: &DetectionSettings,
        now_ms: f64,
    ) -> Option<MistakeProfile>;
}

/// Keys that come from the added numbers, punctuation and capitals rather
/// than from the language's words.
fn is_synthetic_decoration_key(key: &str) -> bool {
    (!key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()))
        || matches!(key.as_bytes(), [b'.' | b',' | b'?' | b'!' | b'A'..=b'Z'])
}

fn result_input_method(result: &TypingTestResult) -> WeakSpotInputMethod {
    if result.romaji_input() {
        WeakSpotInputMethod::Romaji
    } else if result.kana_input() {
        WeakSpotInputMethod::Kana
    } else {
        WeakSpotInputMethod::Direct
    }
}

fn utc_day(ms: f64) -> f64 {
    (ms / MS_PER_DAY).floor()
}

/// The weight of a miss by the UTC days since its run.
fn decay_weight(result: &TypingTestResult, half_life: f64, now_ms: f64) -> f64 {
    match result.date_ms() {
        Some(row) => {
            let age = js::max(0.0, utc_day(now_ms) - utc_day(row));
            libm::pow(0.5, age / half_life)
        }
        None => 1.0,
    }
}

fn miss_totals(rows: &[&TypingTestResult], half_life: DecayHalfLife, now_ms: f64) -> Object {
    let mut totals = Object::new();
    for row in rows {
        let Some(mistakes) = row.mistakes() else { continue };
        let weight = match half_life {
            DecayHalfLife::None => None,
            DecayHalfLife::Days(days) => Some(decay_weight(row, days, now_ms)),
        };
        for (key, count) in js::number_entries(mistakes) {
            if !is_synthetic_decoration_key(&key.to_string_lossy()) {
                js::add_to(&mut totals, key, weight.map_or(count, |w| count * w));
            }
        }
    }
    totals
}

/// The weakness profile of a language and input method. `history` is newest
/// first.
pub fn compute_weakness_profile(
    history: &[TypingTestResult],
    run_logs: &RunLogs,
    language: &str,
    input_method: WeakSpotInputMethod,
    settings: &DetectionSettings,
    now_ms: f64,
) -> MistakeProfile {
    let mut rows: Vec<&TypingTestResult> = history
        .iter()
        .filter(|r| r.language().unwrap_or_default() == language && result_input_method(r) == input_method)
        .collect();
    if let MissWindow::Rows(window) = settings.miss_window
        && rows.len() as f64 > window
    {
        // `slice(0, window)` of a number that is not whole cuts toward 0.
        rows.truncate(window.max(0.0) as usize);
    }
    let misses = miss_totals(&rows, settings.decay_half_life_days, now_ms);

    let logs = rows.iter().filter_map(|r| run_logs.get(r.run_id().filter(|id| !id.is_empty())?));
    let mut intervals = merge_token_intervals(logs.map(|log| extract_token_intervals(log, input_method)));
    intervals.retain(|key, _| !is_synthetic_decoration_key(&key.to_string_lossy()));

    let all: Vec<f64> = intervals.values().flatten().copied().collect();
    let scope_median = median(&all);

    let tokens: IndexSet<JsString> = misses.keys().chain(intervals.keys()).cloned().collect();
    let mut scores: IndexMap<JsString, f64> = IndexMap::new();
    let mut weights = Object::new();
    for token in tokens {
        let miss_count =
            js::number_entries(&misses).find(|(key, _)| **key == token).map_or(0.0, |(_, count)| count);
        let samples = intervals.get(&token).map(Vec::as_slice).unwrap_or_default();
        let timing = compute_token_timing_stats(samples, scope_median, &settings.scoring);
        let verdict = evaluate_token_weakness(miss_count, timing, scope_median, &settings.scoring);
        if verdict.is_weak {
            weights.insert(token.clone(), Value::Number(verdict.score));
            scores.insert(token, verdict.score);
        }
    }

    let weak_token_count = scores.len();
    let mut top: Vec<(JsString, f64)> = scores.into_iter().collect();
    top.sort_by(|(key_a, a), (key_b, b)| {
        js::cmp_numbers(*b, *a).then_with(|| js::code_unit_cmp(key_a, key_b))
    });
    let top_weak_tokens = top.into_iter().take(3).map(|(key, _)| key).collect();
    MistakeProfile { weights, weak_token_count, top_weak_tokens }
}

/// Computed profiles, least recently used dropped first. Call
/// [`Self::invalidate`] when the history or the run logs change.
#[derive(Debug, Clone, Default)]
pub struct MistakeProfileCache {
    entries: IndexMap<String, MistakeProfile>,
}

impl MistakeProfileCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn invalidate(&mut self) {
        self.entries.clear();
    }

    pub fn get(
        &mut self,
        history: &[TypingTestResult],
        run_logs: &RunLogs,
        language: &str,
        input_method: WeakSpotInputMethod,
        settings: &DetectionSettings,
        now_ms: f64,
    ) -> MistakeProfile {
        // With decay the profile ages at each UTC day.
        let day = match settings.decay_half_life_days {
            DecayHalfLife::None => String::new(),
            DecayHalfLife::Days(_) => format!("|day:{}", js::number_to_string(utc_day(now_ms))),
        };
        let key = format!("{language}|{}|{}{day}", input_method.as_str(), detection_settings_key(settings));
        let profile = match self.entries.shift_remove(&key) {
            Some(profile) => profile,
            None => compute_weakness_profile(history, run_logs, language, input_method, settings, now_ms),
        };
        self.entries.insert(key, profile.clone());
        if self.entries.len() > MAX_CACHED_PROFILES {
            self.entries.shift_remove_index(0);
        }
        profile
    }
}

/// The input method a words or time run of the language types with.
pub fn effective_weak_spot_input_method(config: &TypingTestConfig, language: &str) -> WeakSpotInputMethod {
    if is_romaji_input_active(config, language, None) {
        WeakSpotInputMethod::Romaji
    } else if is_kana_input_active(config, language, None) {
        WeakSpotInputMethod::Kana
    } else {
        WeakSpotInputMethod::Direct
    }
}

/// The weak tokens a run starting now samples toward: `None` unless the
/// training is on and there is at least one.
pub(crate) fn weak_spot_bias_profile(
    config: &TypingTestConfig,
    language: &str,
    profiles: &mut dyn MistakeProfiles,
    now_ms: f64,
) -> Option<WeakSpotBiasProfile> {
    if !config.is_weak_spot_training_active() {
        return None;
    }
    let input_method = effective_weak_spot_input_method(config, language);
    let resolved = resolve_weak_spot_settings(config.weak_spot.as_ref());
    let profile = profiles.mistake_profile(language, input_method, &resolved.detection, now_ms)?;
    (profile.weak_token_count >= 1).then_some(WeakSpotBiasProfile {
        input_method,
        weights: profile.weights,
        bias_ratio: resolved.bias_ratio,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeakSpotStatus {
    /// The history is not loaded: show no hint.
    Unavailable,
    NoWeakSpots,
    Active,
}

impl WeakSpotStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            WeakSpotStatus::Unavailable => "unavailable",
            WeakSpotStatus::NoWeakSpots => "no-weak-spots",
            WeakSpotStatus::Active => "active",
        }
    }
}

/// The state of the Weak Spot toggle and its hint.
#[derive(Debug, Clone, PartialEq)]
pub struct WeakSpotGateInfo {
    /// False for the modes without the toggle.
    pub applicable: bool,
    pub status: WeakSpotStatus,
    pub top_weak_tokens: Option<Vec<JsString>>,
    pub weak_token_count: Option<usize>,
}

pub(crate) fn weak_spot_gate(
    config: &TypingTestConfig,
    language: &str,
    profiles: &mut dyn MistakeProfiles,
    now_ms: f64,
) -> WeakSpotGateInfo {
    let gate = |applicable, status| WeakSpotGateInfo {
        applicable,
        status,
        top_weak_tokens: None,
        weak_token_count: None,
    };
    if !config.has_weak_spot_fields() {
        return gate(false, WeakSpotStatus::Active);
    }
    let input_method = effective_weak_spot_input_method(config, language);
    let resolved = resolve_weak_spot_settings(config.weak_spot.as_ref());
    match profiles.mistake_profile(language, input_method, &resolved.detection, now_ms) {
        None => gate(true, WeakSpotStatus::Unavailable),
        Some(profile) if profile.weak_token_count >= 1 => WeakSpotGateInfo {
            top_weak_tokens: Some(profile.top_weak_tokens),
            weak_token_count: Some(profile.weak_token_count),
            ..gate(true, WeakSpotStatus::Active)
        },
        Some(_) => gate(true, WeakSpotStatus::NoWeakSpots),
    }
}

#[cfg(test)]
mod tests {
    use pipette_js_json::parse;

    use super::*;

    #[test]
    fn the_cache_drops_the_profile_used_longest_ago() {
        let result = r#"{"date":"2026-01-01T00:00:00.000Z","wpm":1,"accuracy":1,"wordCount":1,
            "correctChars":1,"incorrectChars":1,"durationSeconds":1,"mode":"words",
            "language":"english","mistakes":{"z":100}}"#;
        let history = [TypingTestResult::from_value(&parse(result).expect("json")).expect("result")];
        let logs = RunLogs::new();
        let mut cache = MistakeProfileCache::new();
        let mut weak = |history: &[TypingTestResult], key: usize| {
            let mut settings = resolve_weak_spot_settings(None).detection;
            settings.scoring.miss_threshold = key as f64;
            let method = WeakSpotInputMethod::Direct;
            cache.get(history, &logs, "english", method, &settings, 0.0).weak_token_count
        };
        for key in 1..=MAX_CACHED_PROFILES {
            assert_eq!(weak(&history, key), 1);
        }
        assert_eq!(weak(&history, 1), 1);
        weak(&history, MAX_CACHED_PROFILES + 1);
        // Still held, so the emptied history is not read.
        assert_eq!(weak(&[], 1), 1);
        assert_eq!(weak(&[], 2), 0);
    }
}
