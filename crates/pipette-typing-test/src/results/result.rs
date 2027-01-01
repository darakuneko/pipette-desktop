// SPDX-License-Identifier: GPL-2.0-or-later
//! `TypingTestResult`, held as the JSON object it is saved as, so that
//! reading and writing a result keeps its properties, their order and any
//! property this version does not know.

use pipette_js_json::{JsString, Object, Value};
use pipette_stats::LocalZone;
use pipette_stats::results as shared;

use crate::js;
use crate::results::{compute_kspc, material_label};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TypingTestResult(pub Object);

impl TypingTestResult {
    /// The object of a value; not a check that it is a valid result (see
    /// `is_valid_typing_test_result`).
    pub fn from_value(value: &Value) -> Option<Self> {
        value.as_object().map(|object| Self(object.clone()))
    }

    pub fn to_value(&self) -> Value {
        Value::Object(self.0.clone())
    }

    /// A property that is neither missing nor null.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key).filter(|v| !matches!(v, Value::Null))
    }

    /// A number property, NaN when it is not a number.
    pub fn number(&self, key: &str) -> f64 {
        self.get(key).and_then(js::as_number).unwrap_or(f64::NAN)
    }

    fn text(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Value::as_str)
    }

    fn truthy(&self, key: &str) -> bool {
        self.get(key).is_some_and(Value::is_truthy)
    }

    /// The ISO date, which also names a result.
    pub fn date(&self) -> &str {
        self.text("date").unwrap_or_default()
    }

    /// The date as `new Date(date).getTime()`.
    pub fn date_ms(&self) -> Option<f64> {
        self.get("date").and_then(pipette_time::date_value_ms)
    }

    pub fn wpm(&self) -> f64 {
        self.number("wpm")
    }

    pub fn accuracy(&self) -> f64 {
        self.number("accuracy")
    }

    pub fn duration_seconds(&self) -> f64 {
        self.number("durationSeconds")
    }

    pub fn mode(&self) -> Option<&str> {
        self.text("mode")
    }

    pub fn language(&self) -> Option<&str> {
        self.text("language")
    }

    pub fn run_id(&self) -> Option<&str> {
        self.text("runId")
    }

    pub fn name(&self) -> Option<&str> {
        self.text("name")
    }

    pub fn file_import_text_name(&self) -> Option<&str> {
        self.text("fileImportTextName")
    }

    /// `String(mode2 ?? '')`.
    pub fn mode2_text(&self) -> String {
        self.get("mode2").map_or_else(String::new, |v| pipette_js_json::js_string(Some(v)))
    }

    pub fn romaji_input(&self) -> bool {
        self.truthy("romajiInput")
    }

    pub fn kana_input(&self) -> bool {
        self.truthy("kanaInput")
    }

    pub fn punctuation(&self) -> bool {
        self.truthy("punctuation")
    }

    pub fn numbers(&self) -> bool {
        self.truthy("numbers")
    }

    pub fn weak_spot_training_mode(&self) -> bool {
        self.truthy("weakSpotTrainingMode")
    }

    pub fn mistakes(&self) -> Option<&Object> {
        self.get("mistakes").and_then(Value::as_object)
    }

    /// Keystrokes (correct characters) per minute.
    pub fn kpm(&self) -> f64 {
        shared::result_kpm(&shared::TypingTestResult {
            correct_chars: self.number("correctChars"),
            duration_seconds: self.duration_seconds(),
            ..shared::TypingTestResult::default()
        })
    }

    pub fn kspc(&self) -> Option<f64> {
        compute_kspc(
            self.get("kspcKeystrokes").and_then(js::as_number)?,
            self.get("kspcChars").and_then(js::as_number)?,
        )
    }

    /// The average time a key was held.
    pub fn avg_hold_ms(&self) -> Option<f64> {
        shared::result_avg_hold_ms(&shared::TypingTestResult {
            hold_sum_ms: self.get("holdSumMs").and_then(js::as_number),
            hold_samples: self.get("holdSamples").and_then(js::as_number),
            ..shared::TypingTestResult::default()
        })
    }

    /// The `typing_test` label the run's keystrokes are recorded under.
    pub fn material_label(&self) -> String {
        material_label(
            self.mode().unwrap_or("words"),
            self.language().unwrap_or_default(),
            self.file_import_text_name(),
        )
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.0.insert(key, value.into());
    }

    pub fn set_name(&mut self, name: &JsString) {
        self.0.insert("name", Value::String(name.clone()));
    }
}

/// The key of the results that count against each other for a best, and of
/// the remembered comparison baseline. The kana and weak spot parts are only
/// there when set, so keys without them stay as they are saved.
pub fn config_key(result: &TypingTestResult) -> String {
    let text = |key, default: &str| {
        result.get(key).map_or_else(|| default.to_owned(), |v| pipette_js_json::js_string(Some(v)))
    };
    let mut out = [
        text("mode", "words"),
        text("mode2", ""),
        text("language", ""),
        text("punctuation", "false"),
        text("numbers", "false"),
        text("romajiInput", "false"),
    ]
    .join("|");
    if result.kana_input() {
        out.push_str("|kana");
    }
    if result.weak_spot_training_mode() {
        out.push_str("|weakspot");
    }
    out
}

/// Whether the result beats every result of the same key.
pub fn is_pb_for_config(result: &TypingTestResult, history: &[TypingTestResult]) -> bool {
    let key = config_key(result);
    let best = history.iter().filter(|r| config_key(r) == key).map(TypingTestResult::wpm).reduce(js::max);
    best.is_none_or(|best| result.wpm() > best)
}

pub fn trim_results(results: &mut Vec<TypingTestResult>, max: usize) {
    results.truncate(max);
}

/// The quick-insert chips of the result name: the keyboard, the material, a
/// local `YYYYMMDDHHmmss` time and the figures. `t` translates a key.
pub fn result_name_chips(
    result: &TypingTestResult,
    t: &dyn Fn(&str) -> String,
    device_name: Option<&str>,
    zone: &LocalZone,
) -> Vec<String> {
    let mut chips = Vec::new();
    chips.extend(device_name.filter(|n| !n.is_empty()).map(str::to_owned));
    let label = result.material_label();
    if !label.is_empty() {
        chips.push(label);
    }
    if let Some(time) = result.date_ms().and_then(|ms| zone.parts(ms)) {
        chips.push(format!(
            "{}{:02}{:02}{:02}{:02}{:02}",
            time.year, time.month, time.day, time.hour, time.minute, time.second
        ));
    }
    let figure = |key: &str, value: f64| format!("{}{}", t(key), js::number_to_string(value));
    chips.push(figure("editor.typingTest.wpm", result.wpm()));
    chips.push(figure("editor.typingTest.kpm", result.kpm()));
    chips.push(figure("editor.typingTest.accuracy", result.accuracy()));
    chips
}
