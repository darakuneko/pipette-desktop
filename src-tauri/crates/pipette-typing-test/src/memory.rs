// SPDX-License-Identifier: GPL-2.0-or-later
//! Pausing and resuming the test of an imported text: the saved snapshot and
//! the state built back from it.

use pipette_js_json::{JsString, Value};

use crate::config::{Mode, TypingTestConfig};
use crate::run_state::{Now, RunStatus, TypingTestState, WordResult};
use crate::value::{self, ObjectBuilder};
use crate::words::supply::WordsForConfig;

/// The progress of a paused test (`TypingTestMemory`). The words come from
/// the text again.
#[derive(Debug, Clone, PartialEq)]
pub struct TypingTestMemory {
    pub text_id: String,
    pub run_id: Option<String>,
    pub current_word_index: usize,
    pub current_input: JsString,
    /// The romaji keys accepted for the current word, so that a half-typed
    /// word, and a waiting ん, resume where they were. Left out when empty.
    pub romaji_keystrokes: JsString,
    pub word_results: Vec<WordResult>,
    pub correct_chars: f64,
    pub incorrect_chars: f64,
    /// Typing time, without the pauses.
    pub elapsed_ms: f64,
    pub wpm_history: Vec<f64>,
    /// The three KSPC fields are all there or all missing.
    pub total_keystrokes: Option<f64>,
    pub confirmed_chars: Option<f64>,
    pub kspc_uncomputable: Option<bool>,
    pub saved_at: String,
}

impl TypingTestMemory {
    /// Reads a snapshot that the settings validation has accepted.
    pub fn from_value(v: &Value) -> Option<Self> {
        Some(Self {
            text_id: value::get_str(v, "textId")?.to_owned(),
            run_id: value::get_str(v, "runId").map(str::to_owned),
            current_word_index: value::get_usize(v, "currentWordIndex")?,
            current_input: value::get_string(v, "currentInput")?,
            romaji_keystrokes: value::get_string(v, "romajiKeystrokes").unwrap_or_else(|| "".into()),
            word_results: value::get_array(v, "wordResults")?
                .iter()
                .filter_map(WordResult::from_value)
                .collect(),
            correct_chars: value::get_f64(v, "correctChars")?,
            incorrect_chars: value::get_f64(v, "incorrectChars")?,
            elapsed_ms: value::get_f64(v, "elapsedMs")?,
            wpm_history: value::get_array(v, "wpmHistory")
                .unwrap_or_default()
                .iter()
                .filter_map(crate::js::as_number)
                .collect(),
            total_keystrokes: value::get_f64(v, "totalKeystrokes"),
            confirmed_chars: value::get_f64(v, "confirmedChars"),
            kspc_uncomputable: value::get_bool(v, "kspcUncomputable"),
            saved_at: value::get_str(v, "savedAt").unwrap_or_default().to_owned(),
        })
    }

    pub fn to_value(&self) -> Value {
        let word_results = self.word_results.iter().map(WordResult::to_value).collect();
        ObjectBuilder::new()
            .set("textId", self.text_id.as_str())
            .opt("runId", self.run_id.as_deref())
            .index("currentWordIndex", self.current_word_index)
            .string("currentInput", &self.current_input)
            .opt(
                "romajiKeystrokes",
                (!self.romaji_keystrokes.is_empty()).then(|| Value::String(self.romaji_keystrokes.clone())),
            )
            .set("wordResults", Value::Array(word_results))
            .number("correctChars", self.correct_chars)
            .number("incorrectChars", self.incorrect_chars)
            .number("elapsedMs", self.elapsed_ms)
            .set("wpmHistory", value::number_array(self.wpm_history.iter().copied()))
            .opt_number("totalKeystrokes", self.total_keystrokes)
            .opt_number("confirmedChars", self.confirmed_chars)
            .opt("kspcUncomputable", self.kspc_uncomputable)
            .set("savedAt", self.saved_at.as_str())
            .build()
    }
}

/// The snapshot of an imported text's test; `None` in other modes.
pub fn build_memory_snapshot(
    state: &TypingTestState,
    config: &TypingTestConfig,
    now: Now,
) -> Option<TypingTestMemory> {
    let Mode::FileImport { text_id } = &config.mode else { return None };
    Some(TypingTestMemory {
        text_id: text_id.clone(),
        run_id: Some(state.run_id.clone()),
        current_word_index: state.current_word_index,
        current_input: state.current_input.clone(),
        romaji_keystrokes: state.romaji_keystrokes.clone(),
        word_results: state.word_results.clone(),
        correct_chars: state.correct_chars,
        incorrect_chars: state.incorrect_chars,
        elapsed_ms: state.start_time.map_or(0.0, |start| crate::js::max(0.0, now.monotonic_ms - start)),
        wpm_history: state.wpm_history.clone(),
        total_keystrokes: Some(state.total_keystrokes),
        confirmed_chars: Some(state.confirmed_chars),
        kspc_uncomputable: Some(state.kspc_uncomputable),
        saved_at: pipette_time::iso_8601_millis(now.wall_ms as i64),
    })
}

/// The state of a snapshot with the text loaded again: running when
/// `resume`, else paused with the time frozen. `now_ms` is monotonic. `text`
/// must have words.
/// `new_run_id` is used for a snapshot without a run id.
pub fn build_restored_state(
    memory: &TypingTestMemory,
    resume: bool,
    text: WordsForConfig,
    now_ms: f64,
    new_run_id: impl FnOnce() -> String,
) -> TypingTestState {
    let index = memory.current_word_index.min(text.words.len().saturating_sub(1));
    let status = if resume { RunStatus::Running } else { RunStatus::Paused };
    let run_id = memory.run_id.clone().unwrap_or_else(new_run_id);
    let mut state = TypingTestState::fresh(text, status, None, run_id);
    state.current_word_index = index;
    state.current_input = memory.current_input.clone();
    state.romaji_keystrokes = memory.romaji_keystrokes.clone();
    state.word_results = memory.word_results.clone();
    state.start_time = Some(now_ms - crate::js::max(0.0, memory.elapsed_ms));
    state.end_time = (!resume).then_some(now_ms);
    state.correct_chars = memory.correct_chars;
    state.incorrect_chars = memory.incorrect_chars;
    state.total_keystrokes = memory.total_keystrokes.unwrap_or(0.0);
    state.confirmed_chars = memory.confirmed_chars.unwrap_or(0.0);
    state.kspc_uncomputable = memory.kspc_uncomputable.unwrap_or(true);
    state.wpm_history = memory.wpm_history.clone();
    // The snapshot holds no kana progress of the current word, no mistakes
    // and no refill seed.
    state.last_raw_word = None;
    state
}
