// SPDX-License-Identifier: GPL-2.0-or-later
//! What a key press registered now should type, for the run log.

use pipette_js_json::JsString;

use crate::config::TypingTestConfig;
use crate::js;
use crate::kana_input::{
    current_kana_mistake_key, is_kana_input_active, kana_next_expected_char, kana_stroke_correct,
};
use crate::key::PhysicalKey;
use crate::romaji::input::{
    expected_romaji_char, expected_romaji_mistake_key, is_romaji_input_active, keystroke_target,
};
use crate::run_state::TypingTestState;

/// The word a keystroke of `key` counts on: the current one, or in romaji
/// input the next one when the key confirms a waiting word-final ん.
pub fn keystroke_word_index(
    state: &TypingTestState,
    config: &TypingTestConfig,
    language: &str,
    key: &str,
) -> usize {
    if is_romaji_input_active(config, language, Some(state.romaji_capable)) {
        keystroke_target(state, Some(key), config).0
    } else {
        state.current_word_index
    }
}

/// The character the current position expects; `None` past the word. `key`
/// is the keystroke being judged, when known.
pub fn derive_expected_char(
    state: &TypingTestState,
    config: &TypingTestConfig,
    language: &str,
    key: Option<&str>,
) -> Option<JsString> {
    let word = state.current_word()?;
    let capable = Some(state.romaji_capable);
    if is_romaji_input_active(config, language, capable) {
        return expected_romaji_char(state, config, key);
    }
    if is_kana_input_active(config, language, capable) {
        return kana_next_expected_char(word, state.kana_char_index, state.kana_awaiting_mark);
    }
    js::char_at(word, js::len(&state.current_input))
}

/// The key a wrong keystroke made now is counted under: in romaji and kana
/// input the segment or kana, else the expected character.
pub fn derive_mistake_key(
    state: &TypingTestState,
    config: &TypingTestConfig,
    language: &str,
    key: Option<&str>,
) -> Option<JsString> {
    let word = state.current_word()?;
    let capable = Some(state.romaji_capable);
    if is_romaji_input_active(config, language, capable) {
        return expected_romaji_mistake_key(state, config, key);
    }
    if is_kana_input_active(config, language, capable) {
        return current_kana_mistake_key(word, state.kana_char_index);
    }
    js::char_at(word, js::len(&state.current_input))
}

/// Kana input's verdict on a keystroke, which the run log uses instead of
/// comparing characters; `None` in the other methods.
pub fn derive_kana_correct_override(
    state: &TypingTestState,
    config: &TypingTestConfig,
    language: &str,
    key: &str,
    code: Option<PhysicalKey>,
    shift: bool,
) -> Option<bool> {
    if !is_kana_input_active(config, language, Some(state.romaji_capable)) {
        return None;
    }
    kana_stroke_correct(state, key, code, shift)
}
