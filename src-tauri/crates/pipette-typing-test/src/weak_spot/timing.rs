// SPDX-License-Identifier: GPL-2.0-or-later
//! The time before each token, from a run's keystroke log. Tokens are the
//! ones mistakes are counted under. A word not typed without a mistake, or
//! whose keystrokes do not match the ones its tokens need exactly (a
//! correction, another spelling), is left out as a whole. The key that submitted the word is not
//! part of it, and the last word of a run may lack the press that ended the
//! run, which the matrix poll often sees only after the run is over.

use indexmap::IndexMap;
use pipette_js_json::JsString;

use crate::js;
use crate::kana_input::{kana_next_expected_char, kana_units_for_word};
use crate::kana_script::to_hiragana;
use crate::romaji::engine::canonical_romaji_segments;
use crate::run_log::{RunKeystroke, RunKeystrokeLog, RunWord};
use crate::words::weighting::WeakSpotInputMethod;

/// A longer gap is a pause, not slow typing.
pub const MAX_VALID_INTERVAL_MS: f64 = 5000.0;
/// A shorter gap is a measurement artifact.
pub const MIN_VALID_INTERVAL_MS: f64 = 10.0;

/// The intervals of each token, in the order the tokens first appear.
pub type TokenIntervals = IndexMap<JsString, Vec<f64>>;

struct ExpectedToken {
    key: JsString,
    strokes: usize,
}

fn expected_tokens(display: &JsString, method: WeakSpotInputMethod) -> Vec<ExpectedToken> {
    match method {
        WeakSpotInputMethod::Direct => {
            js::code_points(display).into_iter().map(|key| ExpectedToken { key, strokes: 1 }).collect()
        }
        WeakSpotInputMethod::Kana => kana_units_for_word(display)
            .into_iter()
            .map(|unit| {
                let key = match unit.char.as_str().and_then(|s| s.chars().next()) {
                    Some(c) => to_hiragana(c).to_string().into(),
                    None => unit.char,
                };
                ExpectedToken { key, strokes: unit.strokes.map_or(1, |s| s.len()) }
            })
            .collect(),
        WeakSpotInputMethod::Romaji => canonical_romaji_segments(display)
            .into_iter()
            .map(|segment| {
                let strokes = segment.encode_utf16().count();
                ExpectedToken { key: segment.into(), strokes }
            })
            .collect(),
    }
}

/// The characters the keystrokes of the word should have expected, in order.
fn spelled_strokes(
    display: &JsString,
    method: WeakSpotInputMethod,
    expected: &[ExpectedToken],
) -> Vec<JsString> {
    match method {
        WeakSpotInputMethod::Direct => expected.iter().map(|t| t.key.clone()).collect(),
        WeakSpotInputMethod::Romaji => expected
            .iter()
            .flat_map(|t| t.key.utf16_units())
            .map(|unit| JsString::from_utf16(vec![unit]))
            .collect(),
        WeakSpotInputMethod::Kana => expected
            .iter()
            .enumerate()
            .flat_map(|(index, token)| {
                (0..token.strokes)
                    .filter_map(move |stroke| kana_next_expected_char(display, index, stroke > 0))
            })
            .collect(),
    }
}

/// The keystrokes that typed the word, when they are exactly the ones needed,
/// each right. `last` is for the last word of the run.
fn clean_keystrokes<'a>(
    word: &'a RunWord,
    method: WeakSpotInputMethod,
    expected: &[ExpectedToken],
    last: bool,
) -> Option<&'a [RunKeystroke]> {
    if word.partial {
        return None;
    }
    let needed: usize = expected.iter().map(|t| t.strokes).sum();
    let mut strokes = word.keystrokes.as_slice();
    // The key that submitted the word expects no character.
    if strokes.len() == needed + 1
        && let Some((submit, typed)) = strokes.split_last()
        && submit.expected_char.is_none()
    {
        strokes = typed;
    }
    let short = last && word.correct && strokes.len() + 1 == needed;
    if (strokes.len() != needed && !short)
        || !strokes.iter().all(|k| k.expected_char.is_some() && k.correct == Some(true))
    {
        return None;
    }
    // Romaji may have been spelled another way, and a word one keystroke
    // short must be missing its last one.
    if method != WeakSpotInputMethod::Romaji && !short {
        return Some(strokes);
    }
    let spelled = spelled_strokes(&word.display, method, expected);
    if !strokes.iter().zip(&spelled).all(|(k, c)| k.expected_char.as_ref() == Some(c)) {
        return None;
    }
    if !short {
        return Some(strokes);
    }
    // Which press of a run of one character ending the word is the missing one
    // is not known.
    let last_char = spelled.get(needed - 1);
    let mut run = needed - 1;
    while run > 0 && spelled.get(run - 1) == last_char {
        run -= 1;
    }
    if run + 1 < needed { strokes.get(..run) } else { Some(strokes) }
}

fn collect_word_intervals(
    word: &RunWord,
    method: WeakSpotInputMethod,
    last: bool,
    sink: &mut TokenIntervals,
) {
    let expected = expected_tokens(&word.display, method);
    if expected.is_empty() {
        return;
    }
    let Some(strokes) = clean_keystrokes(word, method, &expected, last) else { return };
    let mut index = 0;
    for token in expected {
        let onset = index;
        index += token.strokes;
        // Nothing is before the first token: the gap before a word is
        // reading time.
        let (Some(onset_key), Some(previous)) =
            (strokes.get(onset), onset.checked_sub(1).and_then(|i| strokes.get(i)))
        else {
            continue;
        };
        let interval = onset_key.press_ms - previous.press_ms;
        if !(MIN_VALID_INTERVAL_MS..=MAX_VALID_INTERVAL_MS).contains(&interval) {
            continue;
        }
        sink.entry(token.key).or_default().push(interval);
    }
}

/// The intervals of one run; none when an input method took part in it.
pub fn extract_token_intervals(log: &RunKeystrokeLog, method: WeakSpotInputMethod) -> TokenIntervals {
    let mut result = TokenIntervals::new();
    if log.char_correlation_unavailable == Some(true) {
        return result;
    }
    for (index, word) in log.words.iter().enumerate() {
        collect_word_intervals(word, method, index + 1 == log.words.len(), &mut result);
    }
    result
}

/// Joins the intervals of several runs.
pub fn merge_token_intervals(per_log: impl IntoIterator<Item = TokenIntervals>) -> TokenIntervals {
    let mut merged = TokenIntervals::new();
    for log in per_log {
        for (key, intervals) in log {
            merged.entry(key).or_default().extend(intervals);
        }
    }
    merged
}
