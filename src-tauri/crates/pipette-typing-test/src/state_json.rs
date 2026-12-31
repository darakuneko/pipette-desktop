// SPDX-License-Identifier: GPL-2.0-or-later
//! The run state as a JSON value with the property names of
//! `TypingTestState`, for inspecting a run from outside (development tools,
//! recorded tests).

use pipette_js_json::Value;

use crate::config::Quote;
use crate::run_state::{RunStatus, TypingTestState, WordResult};
use crate::value::{self, ObjectBuilder};
use crate::words::weighting::{WeakSpotBiasProfile, WeakSpotInputMethod};

impl WordResult {
    pub fn from_value(v: &Value) -> Option<Self> {
        Some(Self {
            word: value::get_string(v, "word")?,
            typed: value::get_string(v, "typed")?,
            correct: value::get_bool(v, "correct")?,
        })
    }

    pub fn to_value(&self) -> Value {
        ObjectBuilder::new()
            .string("word", &self.word)
            .string("typed", &self.typed)
            .set("correct", self.correct)
            .build()
    }
}

impl WeakSpotBiasProfile {
    pub fn from_value(v: &Value) -> Option<Self> {
        Some(Self {
            input_method: value::get_str(v, "inputMethod").and_then(WeakSpotInputMethod::parse)?,
            weights: value::get(v, "weights")?.as_object()?.clone(),
            bias_ratio: value::get_f64(v, "biasRatio")?,
        })
    }

    pub fn to_value(&self) -> Value {
        ObjectBuilder::new()
            .set("inputMethod", self.input_method.as_str())
            .set("weights", self.weights.clone())
            .number("biasRatio", self.bias_ratio)
            .build()
    }
}

impl TypingTestState {
    pub fn to_value(&self) -> Value {
        let word_results = self.word_results.iter().map(WordResult::to_value).collect();
        ObjectBuilder::new()
            .set("status", self.status.as_str())
            .set("runId", self.run_id.as_str())
            .set("words", value::string_array(&self.words))
            .index("currentWordIndex", self.current_word_index)
            .string("currentInput", &self.current_input)
            .string("compositionText", &self.composition_text)
            .set("wordResults", Value::Array(word_results))
            .set("startTime", self.start_time.map_or(Value::Null, Value::Number))
            .set("endTime", self.end_time.map_or(Value::Null, Value::Number))
            .opt_number("startedAt", self.started_at_ms)
            .opt_number("seenAt", self.seen_at_ms)
            .opt_number("seenWallAt", self.seen_wall_ms)
            .opt("gapped", self.gapped.then_some(true))
            .number("correctChars", self.correct_chars)
            .number("incorrectChars", self.incorrect_chars)
            .number("totalKeystrokes", self.total_keystrokes)
            .number("confirmedChars", self.confirmed_chars)
            .set("kspcUncomputable", self.kspc_uncomputable)
            .set("currentQuote", self.current_quote.as_ref().map_or(Value::Null, Quote::to_value))
            .set("wpmHistory", value::number_array(self.wpm_history.iter().copied()))
            .set("lineBreaks", value::index_array(&self.line_breaks))
            .set("lineIndents", value::string_array(&self.line_indents))
            .string("romajiKeystrokes", &self.romaji_keystrokes)
            .index("kanaCharIndex", self.kana_char_index)
            .set("kanaAwaitingMark", self.kana_awaiting_mark)
            .set("kanaSegmentErred", self.kana_segment_erred)
            .set("romajiCapable", self.romaji_capable)
            .set("mistakes", self.mistakes.clone())
            .set("romajiSegmentErred", self.romaji_segment_erred)
            .set("romajiNextSegmentErred", self.romaji_next_segment_erred)
            .set("missedPositions", value::index_array(&self.missed_positions))
            .opt("weakSpotProfile", self.weak_spot_profile.as_ref().map(WeakSpotBiasProfile::to_value))
            .opt_string("lastRawWord", self.last_raw_word.as_ref())
            .build()
    }

    pub fn from_value(v: &Value) -> Option<Self> {
        let number = |key| value::get_f64(v, key);
        let array = |key| value::get_array(v, key);
        let indexes =
            |key| array(key).map(|items| items.iter().filter_map(crate::js::as_number).map(|n| n as usize));
        Some(Self {
            matcher: Default::default(),
            romaji_next_segment_erred: value::get_bool(v, "romajiNextSegmentErred")?,
            status: value::get_str(v, "status").and_then(RunStatus::parse)?,
            run_id: value::get_str(v, "runId")?.to_owned(),
            words: value::strings(array("words")?),
            current_word_index: value::get_usize(v, "currentWordIndex")?,
            current_input: value::get_string(v, "currentInput")?,
            composition_text: value::get_string(v, "compositionText")?,
            word_results: array("wordResults")?.iter().filter_map(WordResult::from_value).collect(),
            start_time: number("startTime"),
            end_time: number("endTime"),
            started_at_ms: number("startedAt"),
            seen_at_ms: number("seenAt"),
            seen_wall_ms: number("seenWallAt"),
            gapped: value::get_bool(v, "gapped").unwrap_or(false),
            correct_chars: number("correctChars")?,
            incorrect_chars: number("incorrectChars")?,
            total_keystrokes: number("totalKeystrokes")?,
            confirmed_chars: number("confirmedChars")?,
            kspc_uncomputable: value::get_bool(v, "kspcUncomputable")?,
            current_quote: value::get(v, "currentQuote").and_then(Quote::from_value),
            wpm_history: array("wpmHistory")?.iter().filter_map(crate::js::as_number).collect(),
            line_breaks: indexes("lineBreaks")?.collect(),
            line_indents: value::strings(array("lineIndents")?),
            romaji_keystrokes: value::get_string(v, "romajiKeystrokes")?,
            kana_char_index: value::get_usize(v, "kanaCharIndex")?,
            kana_awaiting_mark: value::get_bool(v, "kanaAwaitingMark")?,
            kana_segment_erred: value::get_bool(v, "kanaSegmentErred")?,
            romaji_capable: value::get_bool(v, "romajiCapable")?,
            mistakes: value::get(v, "mistakes")?.as_object()?.clone(),
            romaji_segment_erred: value::get_bool(v, "romajiSegmentErred")?,
            missed_positions: indexes("missedPositions")?.collect(),
            weak_spot_profile: value::get(v, "weakSpotProfile").and_then(WeakSpotBiasProfile::from_value),
            last_raw_word: value::get_string(v, "lastRawWord"),
        })
    }
}
