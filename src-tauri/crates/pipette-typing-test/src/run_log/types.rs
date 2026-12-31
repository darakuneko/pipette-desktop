// SPDX-License-Identifier: GPL-2.0-or-later
//! `RunKeystrokeLog`: the keystrokes of one run, each timed from the run's
//! start. This is the most sensitive data the test keeps; it never leaves the
//! user's devices.

use pipette_js_json::{JsString, Value};

use crate::value::{self, ObjectBuilder};

/// A run with more keystrokes is not saved at all.
pub const MAX_RUN_LOG_EVENTS: usize = 10_000;
/// The same for the estimated size in bytes.
pub const MAX_RUN_LOG_BYTES: usize = 1_000_000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunKeystroke {
    /// Milliseconds from the run's start.
    pub press_ms: f64,
    pub release_ms: Option<f64>,
    pub keycode: f64,
    pub row: f64,
    pub col: f64,
    pub expected_char: Option<JsString>,
    pub correct: Option<bool>,
    /// Whether the key before was still held; `None` when not observed.
    pub overlapped: Option<bool>,
    /// What a wrong keystroke typed.
    pub typed_char: Option<JsString>,
    /// The key a wrong keystroke is counted under.
    pub mistake_key: Option<JsString>,
}

impl RunKeystroke {
    pub fn from_value(v: &Value) -> Option<Self> {
        Some(Self {
            press_ms: value::get_f64(v, "pressMs")?,
            release_ms: value::get_f64(v, "releaseMs"),
            keycode: value::get_f64(v, "keycode")?,
            row: value::get_f64(v, "row")?,
            col: value::get_f64(v, "col")?,
            expected_char: value::get_string(v, "expectedChar"),
            correct: value::get_bool(v, "correct"),
            overlapped: value::get_bool(v, "overlapped"),
            typed_char: value::get_string(v, "typedChar"),
            mistake_key: value::get_string(v, "mistakeKey"),
        })
    }

    pub fn to_value(&self) -> Value {
        ObjectBuilder::new()
            .number("pressMs", self.press_ms)
            .opt_number("releaseMs", self.release_ms)
            .number("keycode", self.keycode)
            .number("row", self.row)
            .number("col", self.col)
            .opt_string("expectedChar", self.expected_char.as_ref())
            .opt("correct", self.correct)
            .opt("overlapped", self.overlapped)
            .opt_string("typedChar", self.typed_char.as_ref())
            .opt_string("mistakeKey", self.mistake_key.as_ref())
            .build()
    }
}

/// The keystrokes of one word with its result.
#[derive(Debug, Clone, PartialEq)]
pub struct RunWord {
    pub index: usize,
    pub display: JsString,
    pub typed: JsString,
    pub correct: bool,
    /// The word the run ended in without submitting it.
    pub partial: bool,
    pub keystrokes: Vec<RunKeystroke>,
}

impl RunWord {
    pub fn from_value(v: &Value) -> Option<Self> {
        Some(Self {
            index: value::get_usize(v, "index")?,
            display: value::get_string(v, "display")?,
            typed: value::get_string(v, "typed")?,
            correct: value::get_bool(v, "correct")?,
            partial: value::get_bool(v, "partial") == Some(true),
            keystrokes: value::get_array(v, "keystrokes")?
                .iter()
                .filter_map(RunKeystroke::from_value)
                .collect(),
        })
    }

    pub fn to_value(&self) -> Value {
        ObjectBuilder::new()
            .index("index", self.index)
            .string("display", &self.display)
            .string("typed", &self.typed)
            .set("correct", self.correct)
            .opt("partial", self.partial.then_some(true))
            .set("keystrokes", Value::Array(self.keystrokes.iter().map(RunKeystroke::to_value).collect()))
            .build()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunKeystrokeLog {
    pub run_id: String,
    pub uid: String,
    /// ISO 8601, the only absolute time of the log.
    pub started_at: String,
    pub duration_ms: f64,
    pub mode: String,
    pub language: String,
    /// Some keystrokes went through an input method.
    pub char_correlation_unavailable: Option<bool>,
    /// Romaji input judged the run, so `expected_char` is romaji while
    /// `display` is the word.
    pub romaji_input: Option<bool>,
    /// The words that end a line. An empty list is one line; `None` is a log
    /// without line structure.
    pub line_breaks: Option<Vec<usize>>,
    pub words: Vec<RunWord>,
}

impl RunKeystrokeLog {
    pub fn from_value(v: &Value) -> Option<Self> {
        let text = |key| value::get_str(v, key).map(str::to_owned);
        Some(Self {
            run_id: text("runId")?,
            uid: text("uid")?,
            started_at: text("startedAt")?,
            duration_ms: value::get_f64(v, "durationMs")?,
            mode: text("mode")?,
            language: text("language")?,
            char_correlation_unavailable: value::get_bool(v, "charCorrelationUnavailable"),
            romaji_input: value::get_bool(v, "romajiInput"),
            line_breaks: value::get_array(v, "lineBreaks")
                .map(|items| items.iter().filter_map(crate::js::as_number).map(|n| n as usize).collect()),
            words: value::get_array(v, "words")?.iter().filter_map(RunWord::from_value).collect(),
        })
    }

    pub fn to_value(&self) -> Value {
        ObjectBuilder::new()
            .set("runId", self.run_id.as_str())
            .set("uid", self.uid.as_str())
            .set("startedAt", self.started_at.as_str())
            .number("durationMs", self.duration_ms)
            .set("mode", self.mode.as_str())
            .set("language", self.language.as_str())
            .opt("charCorrelationUnavailable", self.char_correlation_unavailable)
            .opt("romajiInput", self.romaji_input)
            .opt("lineBreaks", self.line_breaks.as_ref().map(value::index_array))
            .set("words", Value::Array(self.words.iter().map(RunWord::to_value).collect()))
            .build()
    }

    /// The text the store saves, `JSON.stringify(log)`.
    pub fn to_json(&self) -> String {
        pipette_js_json::stringify(&self.to_value())
    }
}
