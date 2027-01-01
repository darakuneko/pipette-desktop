// SPDX-License-Identifier: GPL-2.0-or-later
//! Saved typing test results and the figures derived from them.

use pipette_js_json::Value;
use serde::Serialize;

use crate::{js, kspc};

/// The fields of a saved result that the shared calculations read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TypingTestResult {
    pub date: String,
    pub run_id: Option<String>,
    pub name: Option<String>,
    pub wpm: f64,
    pub accuracy: f64,
    pub word_count: f64,
    pub correct_chars: f64,
    pub duration_seconds: f64,
    pub mode: Option<String>,
    pub language: Option<String>,
    pub file_import_text_name: Option<String>,
    pub romaji_input: bool,
    pub kspc_keystrokes: Option<f64>,
    pub kspc_chars: Option<f64>,
    pub hold_sum_ms: Option<f64>,
    pub hold_samples: Option<f64>,
    pub error_substitutions: Option<f64>,
    pub error_omissions: Option<f64>,
    pub error_insertions: Option<f64>,
    pub error_target_chars: Option<f64>,
}

impl TypingTestResult {
    /// The result a settings file holds, `None` without a date, a WPM and an
    /// accuracy. Malformed optional fields are expected to have been dropped
    /// (`validate_device_prefs` of `pipette-keyboard-data` does it); here a
    /// field of another type reads as absent.
    pub fn from_value(value: &Value) -> Option<Self> {
        let o = value.as_object()?;
        let text = |key: &str| o.get(key).and_then(Value::as_str).map(str::to_owned);
        let number = |key: &str| match o.get(key) {
            Some(Value::Number(n)) => Some(*n),
            _ => None,
        };
        let count = |key: &str| number(key).unwrap_or(f64::NAN);
        Some(Self {
            date: text("date")?,
            wpm: number("wpm")?,
            accuracy: number("accuracy")?,
            run_id: text("runId"),
            name: text("name"),
            word_count: count("wordCount"),
            correct_chars: count("correctChars"),
            duration_seconds: count("durationSeconds"),
            mode: text("mode"),
            language: text("language"),
            file_import_text_name: text("fileImportTextName"),
            romaji_input: o.get("romajiInput").is_some_and(Value::is_truthy),
            kspc_keystrokes: number("kspcKeystrokes"),
            kspc_chars: number("kspcChars"),
            hold_sum_ms: number("holdSumMs"),
            hold_samples: number("holdSamples"),
            error_substitutions: number("errorSubstitutions"),
            error_omissions: number("errorOmissions"),
            error_insertions: number("errorInsertions"),
            error_target_chars: number("errorTargetChars"),
        })
    }
}

/// The label a run's material is recorded and filtered under.
pub fn material_label(mode: &str, language: &str, file_import_name: Option<&str>) -> String {
    match mode {
        "fileImport" => file_import_name.unwrap_or("fileImport").to_owned(),
        "tatoeba" => format!("tatoeba-{language}"),
        _ => format!("{mode} ({language})"),
    }
}

/// [`material_label`] of a saved result.
pub fn typing_test_result_material_label(result: &TypingTestResult) -> String {
    material_label(
        result.mode.as_deref().unwrap_or("words"),
        result.language.as_deref().unwrap_or(""),
        result.file_import_text_name.as_deref(),
    )
}

/// Keystrokes per minute from the characters and the duration.
pub fn result_kpm(result: &TypingTestResult) -> f64 {
    if result.duration_seconds > 0.0 {
        js::round((result.correct_chars * 60.0) / result.duration_seconds)
    } else {
        0.0
    }
}

pub fn result_kspc(result: &TypingTestResult) -> Option<f64> {
    kspc::compute_kspc(result.kspc_keystrokes?, result.kspc_chars?)
}

/// The mean time a key was held, in ms.
pub fn result_avg_hold_ms(result: &TypingTestResult) -> Option<f64> {
    let (sum, samples) = (result.hold_sum_ms?, result.hold_samples?);
    (samples > 0.0).then_some(sum / samples)
}

/// Substitutions, omissions and insertions against the characters they were
/// counted over.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorClassCounts {
    pub substitutions: f64,
    pub omissions: f64,
    pub insertions: f64,
    pub target_chars: f64,
}

/// A result's error counts, `None` unless all four are there.
pub fn error_class_group(result: &TypingTestResult) -> Option<ErrorClassCounts> {
    Some(ErrorClassCounts {
        substitutions: result.error_substitutions?,
        omissions: result.error_omissions?,
        insertions: result.error_insertions?,
        target_chars: result.error_target_chars?,
    })
}

/// The counts summed over the results that have them; `None` when no
/// character was counted.
pub fn sum_error_class_groups<'a>(
    results: impl IntoIterator<Item = &'a TypingTestResult>,
) -> Option<ErrorClassCounts> {
    let mut total = ErrorClassCounts::default();
    for group in results.into_iter().filter_map(error_class_group) {
        total.substitutions += group.substitutions;
        total.omissions += group.omissions;
        total.insertions += group.insertions;
        total.target_chars += group.target_chars;
    }
    (total.target_chars > 0.0).then_some(total)
}
