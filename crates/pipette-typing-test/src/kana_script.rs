// SPDX-License-Identifier: GPL-2.0-or-later
//! Hiragana and katakana, and which text the kana engines can type.

use pipette_js_json::JsString;

pub use pipette_typing_text::is_kana_only_text;

/// The punctuation the romaji engine types inside otherwise kana text.
pub const ROMAJI_PUNCTUATION: [&str; 4] = ["。", "、", "？", "！"];

pub fn is_romaji_punctuation(text: &str) -> bool {
    ROMAJI_PUNCTUATION.contains(&text)
}

/// The hiragana of a katakana from ァ to ヶ; other characters as they are.
pub fn to_hiragana(c: char) -> char {
    match c {
        '\u{30a1}'..='\u{30f6}' => char::from_u32(u32::from(c) - 0x60).unwrap_or(c),
        _ => c,
    }
}

/// The katakana of a hiragana from ぁ to ゖ; other characters as they are.
pub fn to_katakana(c: char) -> char {
    match c {
        '\u{3041}'..='\u{3096}' => char::from_u32(u32::from(c) + 0x60).unwrap_or(c),
        _ => c,
    }
}

/// The hiragana of each code point of `word`, with U+FFFD for a lone
/// surrogate.
pub(crate) fn hiragana_points(word: &JsString) -> Vec<String> {
    word.to_string_lossy().chars().map(|c| to_hiragana(c).to_string()).collect()
}
