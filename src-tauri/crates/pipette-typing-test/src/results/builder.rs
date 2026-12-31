// SPDX-License-Identifier: GPL-2.0-or-later
//! Turning a finished run into its saved result.

use pipette_js_json::{JsString, Object, Value};

use crate::config::{Mode, TatoebaPattern, TypingTestConfig};
use crate::errors::classify_word_results;
use crate::js;
use crate::results::{TypingTestResult, compute_kspc};
use crate::run_state::WordResult;
use crate::value::{self, ObjectBuilder};

pub fn compute_raw_wpm(total_chars: f64, duration_ms: f64) -> f64 {
    if duration_ms <= 0.0 {
        return 0.0;
    }
    js::round((total_chars / 5.0) / (duration_ms / 60000.0))
}

/// 100 minus the variation of the WPM samples in percent, at least 0.
pub fn compute_consistency(wpm_history: &[f64]) -> f64 {
    if wpm_history.len() <= 1 {
        return 100.0;
    }
    let n = wpm_history.len() as f64;
    let mean = wpm_history.iter().fold(0.0, |a, b| a + b) / n;
    if mean == 0.0 {
        return 100.0;
    }
    let variance = wpm_history.iter().fold(0.0, |sum, v| sum + (v - mean) * (v - mean)) / n;
    let cv = (variance.sqrt() / mean) * 100.0;
    js::max(0.0, js::round(100.0 - cv))
}

/// The `mode2` of a config: what groups its results within the mode.
pub fn derive_mode2(config: &TypingTestConfig) -> Value {
    match &config.mode {
        Mode::Words { word_count } => Value::Number(*word_count),
        Mode::Time { duration } => Value::Number(*duration),
        Mode::Quote { quote_length } => Value::from(quote_length.as_str()),
        Mode::FileImport { text_id } => Value::from(text_id.as_str()),
        Mode::Tatoeba { language, pattern, line_count, duration } => {
            let unit = if *pattern == TatoebaPattern::Lines { line_count } else { duration };
            Value::from(format!("{language}|{}|{}", pattern.as_str(), js::number_to_string(*unit)))
        }
    }
}

/// A finished run.
#[derive(Debug, Clone)]
pub struct ResultInput<'a> {
    /// `new Date().toISOString()` of the save.
    pub date: String,
    pub run_id: Option<&'a str>,
    pub correct_chars: f64,
    pub incorrect_chars: f64,
    pub word_count: f64,
    pub wpm: f64,
    pub accuracy: f64,
    pub elapsed_ms: f64,
    pub config: &'a TypingTestConfig,
    pub language: &'a str,
    pub wpm_history: &'a [f64],
    /// The imported text's name, only used in fileImport mode.
    pub file_import_text_name: Option<&'a JsString>,
    /// Romaji input judged the run (not only asked for in the config).
    pub romaji_active: bool,
    pub kana_active: bool,
    pub mistakes: &'a Object,
    pub total_keystrokes: f64,
    pub confirmed_chars: f64,
    pub kspc_uncomputable: bool,
    pub word_results: &'a [WordResult],
    /// The sum and count of the key hold times of the run's log.
    pub hold_stats: Option<(f64, f64)>,
    /// The run sampled toward weak tokens.
    pub weak_spot_training_mode: bool,
    /// The settings that run used.
    pub weak_spot_settings: Option<Value>,
}

/// The saved result of a run. Properties without a value are left out, as
/// `JSON.stringify` leaves out `undefined`.
pub fn build_typing_test_result(input: ResultInput<'_>) -> TypingTestResult {
    let total_chars = input.correct_chars + input.incorrect_chars;
    let config = input.config;
    let word_time = config.has_weak_spot_fields().then_some(config);
    let kspc = (!input.kspc_uncomputable)
        .then(|| compute_kspc(input.total_keystrokes, input.confirmed_chars))
        .flatten();
    // Romaji and kana input reject a wrong key in place, so their words are
    // always typed right and say nothing about errors.
    let errors = (!input.romaji_active && !input.kana_active && !input.word_results.is_empty())
        .then(|| classify_word_results(input.word_results))
        .filter(|c| c.target_chars > 0.0);
    let tatoeba_language = match &config.mode {
        Mode::Tatoeba { language, .. } => Some(language.as_str()),
        _ => None,
    };
    let is_file_import = matches!(config.mode, Mode::FileImport { .. });
    let weak = input.weak_spot_training_mode;
    let hold = input.hold_stats.filter(|&(_, samples)| samples > 0.0);
    let object = ObjectBuilder::new()
        .set("date", input.date)
        .opt("runId", input.run_id)
        .number("wpm", input.wpm)
        .number("accuracy", input.accuracy)
        .number("wordCount", input.word_count)
        .number("correctChars", input.correct_chars)
        .number("incorrectChars", input.incorrect_chars)
        .number("durationSeconds", js::round(input.elapsed_ms / 1000.0))
        .number("rawWpm", compute_raw_wpm(total_chars, input.elapsed_ms))
        .set("mode", config.mode.as_str())
        .set("mode2", derive_mode2(config))
        .opt_string("fileImportTextName", input.file_import_text_name.filter(|_| is_file_import))
        .set("language", tatoeba_language.unwrap_or(input.language))
        .opt("punctuation", word_time.map(|c| c.punctuation))
        .opt("numbers", word_time.map(|c| c.numbers))
        .opt("romajiInput", input.romaji_active.then_some(true))
        .opt("kanaInput", input.kana_active.then_some(true))
        .opt("weakSpotTrainingMode", weak.then_some(true))
        .opt("weakSpotSettings", input.weak_spot_settings.filter(|_| weak))
        .number("consistency", compute_consistency(input.wpm_history))
        .set("wpmHistory", value::number_array(input.wpm_history.iter().copied()))
        .opt("mistakes", (!input.mistakes.is_empty()).then(|| input.mistakes.clone()))
        .opt_number("kspcKeystrokes", kspc.map(|_| input.total_keystrokes))
        .opt_number("kspcChars", kspc.map(|_| input.confirmed_chars))
        .opt_number("holdSumMs", hold.map(|(sum, _)| sum))
        .opt_number("holdSamples", hold.map(|(_, samples)| samples))
        .opt_number("errorSubstitutions", errors.map(|e| e.substitutions))
        .opt_number("errorOmissions", errors.map(|e| e.omissions))
        .opt_number("errorInsertions", errors.map(|e| e.insertions))
        .opt_number("errorTargetChars", errors.map(|e| e.target_chars))
        .object();
    TypingTestResult(object)
}
