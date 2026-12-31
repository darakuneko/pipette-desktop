// SPDX-License-Identifier: GPL-2.0-or-later
//! JIS kana input: a kana word pack typed by physical key and Shift, without
//! an IME.
//!
//! A key without a shifted kana takes either Shift state, so Shift held
//! through a small kana does not spoil the next key.

use std::sync::Arc;

use pipette_js_json::JsString;
use pipette_keycodes::KeycodeTable;

use crate::config::TypingTestConfig;
use crate::js;
use crate::kana_script::to_hiragana;
use crate::key::PhysicalKey;
use crate::romaji::input::{
    is_kana_input_selected, is_line_end_enter_required, is_romaji_capable, is_romaji_input_enabled,
    romaji_detail,
};
use crate::run_state::{RunContext, RunStatus, TypingTestState, WordResult, is_submit_key};

/// One physical keystroke of a kana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KanaStroke {
    pub key: PhysicalKey,
    pub shift: bool,
}

/// The JIS kana layout: the kana of each key without and with Shift.
pub const KANA_LAYOUT: [(PhysicalKey, char, Option<char>); 48] = {
    use PhysicalKey::*;
    [
        (Digit1, 'ぬ', None),
        (Digit2, 'ふ', None),
        (Digit3, 'あ', Some('ぁ')),
        (Digit4, 'う', Some('ぅ')),
        (Digit5, 'え', Some('ぇ')),
        (Digit6, 'お', Some('ぉ')),
        (Digit7, 'や', Some('ゃ')),
        (Digit8, 'ゆ', Some('ゅ')),
        (Digit9, 'よ', Some('ょ')),
        (Digit0, 'わ', Some('を')),
        (Minus, 'ほ', None),
        (Equal, 'へ', None),
        (IntlYen, 'ー', None),
        (KeyQ, 'た', None),
        (KeyW, 'て', None),
        (KeyE, 'い', Some('ぃ')),
        (KeyR, 'す', None),
        (KeyT, 'か', None),
        (KeyY, 'ん', None),
        (KeyU, 'な', None),
        (KeyI, 'に', None),
        (KeyO, 'ら', None),
        (KeyP, 'せ', None),
        (BracketLeft, '゛', None),
        (BracketRight, '゜', None),
        (KeyA, 'ち', None),
        (KeyS, 'と', None),
        (KeyD, 'し', None),
        (KeyF, 'は', None),
        (KeyG, 'き', None),
        (KeyH, 'く', None),
        (KeyJ, 'ま', None),
        (KeyK, 'の', None),
        (KeyL, 'り', None),
        (Semicolon, 'れ', None),
        (Quote, 'け', None),
        (Backslash, 'む', None),
        (KeyZ, 'つ', Some('っ')),
        (KeyX, 'さ', None),
        (KeyC, 'そ', None),
        (KeyV, 'ひ', None),
        (KeyB, 'こ', None),
        (KeyN, 'み', None),
        (KeyM, 'も', None),
        (Comma, 'ね', None),
        (Period, 'る', None),
        (Slash, 'め', None),
        (IntlRo, 'ろ', None),
    ]
};

/// Each dakuten kana and its base: the base key, then ゛.
const DAKUTEN_BASE: [(char, char); 21] = [
    ('が', 'か'),
    ('ぎ', 'き'),
    ('ぐ', 'く'),
    ('げ', 'け'),
    ('ご', 'こ'),
    ('ざ', 'さ'),
    ('じ', 'し'),
    ('ず', 'す'),
    ('ぜ', 'せ'),
    ('ぞ', 'そ'),
    ('だ', 'た'),
    ('ぢ', 'ち'),
    ('づ', 'つ'),
    ('で', 'て'),
    ('ど', 'と'),
    ('ば', 'は'),
    ('び', 'ひ'),
    ('ぶ', 'ふ'),
    ('べ', 'へ'),
    ('ぼ', 'ほ'),
    ('ゔ', 'う'),
];

/// Each handakuten kana and its base: the base key, then ゜.
const HANDAKUTEN_BASE: [(char, char); 5] =
    [('ぱ', 'は'), ('ぴ', 'ひ'), ('ぷ', 'ふ'), ('ぺ', 'へ'), ('ぽ', 'ほ')];

/// The keycodes of the JIS and ISO positions that type a kana but have no
/// character of their own.
const KANA_UNPRINTED_JIS_QMKIDS: [&str; 4] = ["KC_RO", "KC_JYEN", "KC_NONUS_HASH", "KC_NONUS_BSLASH"];

/// Whether a keycode is one of the positions that type a kana only in kana
/// mode.
pub fn is_kana_physical_position_keycode(table: &KeycodeTable, code: u16) -> bool {
    KANA_UNPRINTED_JIS_QMKIDS.contains(&table.serialize(code).as_str())
}

fn layout_entry(key: PhysicalKey) -> Option<(char, Option<char>)> {
    KANA_LAYOUT.iter().find(|&&(k, _, _)| k == key).map(|&(_, plain, shifted)| (plain, shifted))
}

fn direct_stroke(c: char) -> Option<KanaStroke> {
    KANA_LAYOUT.iter().find_map(|&(key, plain, shifted)| {
        if plain == c {
            Some(KanaStroke { key, shift: false })
        } else {
            (shifted == Some(c)).then_some(KanaStroke { key, shift: true })
        }
    })
}

/// Whether the keystroke on `actual` (`None` for a key outside the enum or
/// no key) is the wanted stroke.
pub fn stroke_matches(want: KanaStroke, actual: Option<PhysicalKey>, actual_shift: bool) -> bool {
    if actual != Some(want.key) {
        return false;
    }
    let has_shifted = layout_entry(want.key).is_some_and(|(_, shifted)| shifted.is_some());
    !has_shifted || want.shift == actual_shift
}

/// The strokes of one hiragana, or `None` when the layout has no key for it.
pub fn strokes_for_kana(c: char) -> Option<Vec<KanaStroke>> {
    if let Some(stroke) = direct_stroke(c) {
        return Some(vec![stroke]);
    }
    let marked = |table: &[(char, char)], mark: PhysicalKey| {
        let base = table.iter().find(|&&(k, _)| k == c).map(|&(_, base)| base)?;
        Some(vec![direct_stroke(base)?, KanaStroke { key: mark, shift: false }])
    };
    marked(&DAKUTEN_BASE, PhysicalKey::BracketLeft)
        .or_else(|| marked(&HANDAKUTEN_BASE, PhysicalKey::BracketRight))
}

fn strokes_for_text(c: &JsString) -> Option<Vec<KanaStroke>> {
    let mut chars = c.as_str()?.chars();
    let (first, None) = (chars.next()?, chars.next()) else { return None };
    strokes_for_kana(to_hiragana(first))
}

/// One character of a word as kana input judges it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanaUnit {
    /// The hiragana to type, or the word's own character when it has no
    /// strokes.
    pub char: JsString,
    /// `None`: matched against the character the key types.
    pub strokes: Option<Vec<KanaStroke>>,
    /// A single stroke with Shift.
    pub needs_shift: bool,
}

fn kana_unit(raw: JsString) -> KanaUnit {
    let strokes = strokes_for_text(&raw);
    let needs_shift = matches!(strokes.as_deref(), Some([stroke]) if stroke.shift);
    let char = match (&strokes, raw.as_str().and_then(|s| s.chars().next())) {
        (Some(_), Some(c)) => to_hiragana(c).to_string().into(),
        _ => raw,
    };
    KanaUnit { char, strokes, needs_shift }
}

pub fn kana_units_for_word(word: &JsString) -> Vec<KanaUnit> {
    js::code_points(word).into_iter().map(kana_unit).collect()
}

/// [`kana_units_for_word`] at `index`, without the others.
fn kana_unit_at(word: &JsString, index: usize) -> Option<KanaUnit> {
    match word.as_str() {
        Some(text) => text.chars().nth(index).map(|c| kana_unit(c.to_string().into())),
        None => js::code_points(word).into_iter().nth(index).map(kana_unit),
    }
}

/// The length of [`kana_units_for_word`].
fn kana_unit_count(word: &JsString) -> usize {
    word.as_str().map_or_else(|| js::code_points(word).len(), |text| text.chars().count())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeStatus {
    Reject,
    /// The first of two strokes.
    Accept,
    Complete,
}

impl StrokeStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            StrokeStatus::Reject => "reject",
            StrokeStatus::Accept => "accept",
            StrokeStatus::Complete => "complete",
        }
    }
}

/// Judges one keystroke against a unit. `key` is the character the key
/// types, for units without strokes.
pub fn try_accept_stroke(
    unit: &KanaUnit,
    awaiting_mark: bool,
    code: Option<PhysicalKey>,
    shift: bool,
    key: &str,
) -> StrokeStatus {
    let Some(strokes) = &unit.strokes else {
        return if unit.char.as_str() == Some(key) { StrokeStatus::Complete } else { StrokeStatus::Reject };
    };
    let index = usize::from(awaiting_mark);
    match strokes.get(index) {
        Some(&want) if stroke_matches(want, code, shift) => {
            if index + 1 == strokes.len() {
                StrokeStatus::Complete
            } else {
                StrokeStatus::Accept
            }
        }
        _ => StrokeStatus::Reject,
    }
}

pub fn is_kana_input_active(
    config: &TypingTestConfig,
    language: &str,
    text_romaji_capable: Option<bool>,
) -> bool {
    is_romaji_input_enabled(config)
        && is_romaji_capable(config, language, text_romaji_capable)
        && is_kana_input_selected(config)
}

/// What a key does while kana input judges the run. Space and Backspace do
/// nothing; Enter only commits a finished line-end word.
pub fn process_kana_key(
    state: &mut TypingTestState,
    key: &str,
    code: Option<PhysicalKey>,
    shift: bool,
    config: &TypingTestConfig,
    language: &str,
    ctx: &mut RunContext<'_>,
) {
    if is_submit_key(key) {
        return;
    }
    if key == "Enter" {
        if state.status != RunStatus::Running {
            return;
        }
        let Some(word) = state.current_word() else { return };
        if state.kana_char_index >= kana_unit_count(word)
            && state.line_breaks.contains(&state.current_word_index)
            && is_line_end_enter_required(config)
        {
            commit_kana_word(state, config, language, ctx);
        }
        return;
    }
    let Some(code) = code else { return };
    if key == "Backspace" || js::len(&key.into()) != 1 {
        return;
    }
    if state.status == RunStatus::Waiting {
        state.status = RunStatus::Running;
        state.start_time = Some(ctx.now.monotonic_ms);
    }
    handle_kana_stroke(state, key, Some(code), shift, config, language, ctx);
}

fn commit_kana_word(
    state: &mut TypingTestState,
    config: &TypingTestConfig,
    language: &str,
    ctx: &mut RunContext<'_>,
) {
    let Some(word) = state.current_word().cloned() else { return };
    // A rejected stroke never advances, so the word was typed as it is.
    state.word_results.push(WordResult { typed: word.clone(), word, correct: true });
    state.current_input = "".into();
    state.kana_char_index = 0;
    state.kana_awaiting_mark = false;
    state.kana_segment_erred = false;
    state.missed_positions.clear();
    state.current_word_index += 1;
    state.advance_after_word(config, language, ctx);
}

/// One stroke: counted as a correct or incorrect character, and a finished
/// kana with a rejected stroke in it as one mistake.
fn handle_kana_stroke(
    state: &mut TypingTestState,
    key: &str,
    code: Option<PhysicalKey>,
    shift: bool,
    config: &TypingTestConfig,
    language: &str,
    ctx: &mut RunContext<'_>,
) {
    let Some(word) = state.current_word() else { return };
    let unit_count = kana_unit_count(word);
    let Some(unit) = kana_unit_at(word, state.kana_char_index) else { return };
    let result = try_accept_stroke(&unit, state.kana_awaiting_mark, code, shift, key);
    if result == StrokeStatus::Reject {
        state.incorrect_chars += 1.0;
        state.kana_segment_erred = true;
        return;
    }
    state.correct_chars += 1.0;
    state.confirmed_chars += 1.0;
    if result == StrokeStatus::Accept {
        state.kana_awaiting_mark = true;
        return;
    }
    if state.kana_segment_erred {
        js::add_to(&mut state.mistakes, &unit.char, 1.0);
        state.kana_segment_erred = false;
    }
    state.kana_char_index += 1;
    state.kana_awaiting_mark = false;
    if state.kana_char_index >= unit_count {
        if state.line_breaks.contains(&state.current_word_index) && is_line_end_enter_required(config) {
            return;
        }
        commit_kana_word(state, config, language, ctx);
    }
}

/// The units of every word of the run, for the guide. It only changes with
/// the word list.
pub fn build_kana_words_table(
    config: &TypingTestConfig,
    language: &str,
    state: &TypingTestState,
) -> Option<Arc<[Vec<KanaUnit>]>> {
    is_kana_input_active(config, language, Some(state.romaji_capable))
        .then(|| state.words.iter().map(kana_units_for_word).collect())
}

/// How far the current word is typed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KanaProgress {
    pub word_index: usize,
    pub kana_completed: usize,
    pub line_count: f64,
    pub show_row: bool,
}

pub fn build_kana_guide_progress(
    config: &TypingTestConfig,
    language: &str,
    state: &TypingTestState,
    words_table: Option<&[Vec<KanaUnit>]>,
) -> Option<KanaProgress> {
    if !is_kana_input_active(config, language, Some(state.romaji_capable)) {
        return None;
    }
    words_table?.get(state.current_word_index)?;
    let line_count = romaji_detail(config).and_then(|d| d.guide_line_count).unwrap_or(1.0);
    Some(KanaProgress {
        word_index: state.current_word_index,
        kana_completed: state.kana_char_index,
        line_count,
        show_row: line_count > 0.0,
    })
}

/// The kana guide as it is shown.
#[derive(Debug, Clone, PartialEq)]
pub struct KanaGuide {
    pub word_index: usize,
    pub kana_completed: usize,
    pub words: Arc<[Vec<KanaUnit>]>,
    pub line_count: f64,
    pub show_row: bool,
}

impl KanaGuide {
    pub fn new(progress: KanaProgress, words: Arc<[Vec<KanaUnit>]>) -> Self {
        Self {
            word_index: progress.word_index,
            kana_completed: progress.kana_completed,
            words,
            line_count: progress.line_count,
            show_row: progress.show_row,
        }
    }

    /// The units of the current word still to type.
    pub fn remaining(&self) -> &[KanaUnit] {
        let word = self.words.get(self.word_index);
        word.and_then(|units| units.get(self.kana_completed..)).unwrap_or_default()
    }
}

/// The symbol the pending stroke types: the base kana, then ゛ or ゜.
pub fn kana_next_expected_char(word: &JsString, char_index: usize, awaiting_mark: bool) -> Option<JsString> {
    let unit = kana_unit_at(word, char_index)?;
    let stroke = match &unit.strokes {
        Some(strokes) => strokes.get(usize::from(awaiting_mark)).copied(),
        None => None,
    };
    let Some(stroke) = stroke else { return Some(unit.char) };
    let (plain, shifted) = layout_entry(stroke.key)?;
    let symbol = if stroke.shift { shifted.unwrap_or(plain) } else { plain };
    Some(symbol.to_string().into())
}

/// The mistake key of a stroke rejected now: the target kana.
pub fn current_kana_mistake_key(word: &JsString, char_index: usize) -> Option<JsString> {
    kana_unit_at(word, char_index).map(|unit| unit.char)
}

/// Whether this keystroke is right, as [`process_kana_key`] judges it: the
/// run log uses it in place of comparing characters. `None` without a
/// physical key or a current kana.
pub fn kana_stroke_correct(
    state: &TypingTestState,
    key: &str,
    code: Option<PhysicalKey>,
    shift: bool,
) -> Option<bool> {
    let code = code?;
    let unit = kana_unit_at(state.current_word()?, state.kana_char_index)?;
    let status = try_accept_stroke(&unit, state.kana_awaiting_mark, Some(code), shift, key);
    Some(status != StrokeStatus::Reject)
}
