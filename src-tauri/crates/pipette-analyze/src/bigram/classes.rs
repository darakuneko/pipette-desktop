// SPDX-License-Identifier: GPL-2.0-or-later
//! Hand-usage classes (left, right, alternation, repetition; CHI 2018 Table
//! 3) and word position (initiation or in word) of the key pairs.

use pipette_keycodes::{KeycodeTable, extract_basic_key};
use pipette_layout::ergonomics::{FingerType, HandType};
use pipette_typing_analytics::bigram_aggregate::avg_iki_from_hist;
use serde::Serialize;

use super::{BigramEntry, HistTotal, KeycodeFingers, parse_bigram_id, resolve_pair_fingers_from_codes};
use crate::profile::BIGRAM_MIN_COUNT;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BigramClass {
    Left,
    Right,
    Alternation,
    Repetition,
    Unknown,
}

impl BigramClass {
    /// The classes a pair can be put in, in table order.
    pub const CLASSIFIED: [Self; 4] = [Self::Left, Self::Right, Self::Alternation, Self::Repetition];

    /// The stored form; the last part of `analyze.bigrams.classes.className.*`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Alternation => "alternation",
            Self::Repetition => "repetition",
            Self::Unknown => "unknown",
        }
    }
}

/// Unknown without both fingers; the same key twice is a repetition; then by
/// hands. Two keys of one finger count for their hand.
pub fn classify_bigram(
    prev: Option<FingerType>,
    curr: Option<FingerType>,
    same_keycode: bool,
) -> BigramClass {
    let (Some(prev), Some(curr)) = (prev, curr) else { return BigramClass::Unknown };
    if same_keycode {
        BigramClass::Repetition
    } else if prev.hand() != curr.hand() {
        BigramClass::Alternation
    } else if prev.hand() == HandType::Left {
        BigramClass::Left
    } else {
        BigramClass::Right
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ClassTotals {
    pub left: HistTotal,
    pub right: HistTotal,
    pub alternation: HistTotal,
    pub repetition: HistTotal,
}

impl ClassTotals {
    pub fn get(&self, class: BigramClass) -> Option<&HistTotal> {
        match class {
            BigramClass::Left => Some(&self.left),
            BigramClass::Right => Some(&self.right),
            BigramClass::Alternation => Some(&self.alternation),
            BigramClass::Repetition => Some(&self.repetition),
            BigramClass::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassAggregate {
    pub totals: ClassTotals,
    /// Pairs of a malformed id or a key without a finger.
    pub unknown_count: f64,
    pub total_count: f64,
}

/// Sums the pairs by class. `filter` sees each readable pair; one it rejects
/// is not counted at all.
pub fn aggregate_bigram_classes(
    entries: &[BigramEntry],
    fingers: &KeycodeFingers,
    filter: Option<&dyn Fn(i64, i64) -> bool>,
) -> ClassAggregate {
    let mut out = ClassAggregate::default();
    for entry in entries {
        let Some((prev, curr)) = parse_bigram_id(&entry.ngram_id) else {
            out.unknown_count += entry.count;
            out.total_count += entry.count;
            continue;
        };
        if filter.is_some_and(|keep| !keep(prev, curr)) {
            continue;
        }
        out.total_count += entry.count;
        let pair = resolve_pair_fingers_from_codes(prev, curr, fingers);
        let total = match classify_bigram(pair.prev, pair.curr, pair.same_keycode) {
            BigramClass::Left => &mut out.totals.left,
            BigramClass::Right => &mut out.totals.right,
            BigramClass::Alternation => &mut out.totals.alternation,
            BigramClass::Repetition => &mut out.totals.repetition,
            BigramClass::Unknown => {
                out.unknown_count += entry.count;
                continue;
            }
        };
        total.add(entry.count, &entry.hist);
    }
    out
}

/// The average interval of a class with enough pairs to read.
pub fn class_avg_or_none(total: &HistTotal) -> Option<f64> {
    if total.count < BIGRAM_MIN_COUNT {
        return None;
    }
    avg_iki_from_hist(&total.hist)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WordPosition {
    /// The first pair after a space or enter.
    Initiation,
    InWord,
    /// The pair ends the word.
    Excluded,
}

impl WordPosition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Initiation => "initiation",
            Self::InWord => "inWord",
            Self::Excluded => "excluded",
        }
    }
}

/// The basic key a tap of a layer-tap, mod-tap or swap-hands-tap sends; other
/// codes as they are. `table` must translate with the recording protocol.
///
/// The bigrams do not record whether such a key was held, so holding it
/// counts as tapping it.
pub fn tap_keycode_of(table: &KeycodeTable, code: i64) -> i64 {
    if table.is_lt_keycode(code) || table.is_mod_tap_keycode(code) || table.is_sht_keycode(code) {
        extract_basic_key(code)
    } else {
        code
    }
}

/// `unwrap_taps` reads dual-role keys as the key they tap; only when the
/// recording protocol is known.
pub fn classify_word_position(table: &KeycodeTable, prev: i64, curr: i64, unwrap_taps: bool) -> WordPosition {
    let separators = [table.deserialize("KC_SPACE"), table.deserialize("KC_ENTER")];
    let resolve = |code| if unwrap_taps { tap_keycode_of(table, code) } else { code };
    if separators.contains(&resolve(curr)) {
        WordPosition::Excluded
    } else if separators.contains(&resolve(prev)) {
        WordPosition::Initiation
    } else {
        WordPosition::InWord
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordPositionAggregate {
    pub initiation: HistTotal,
    pub in_word: HistTotal,
    /// Pairs that end a word, in neither total.
    pub excluded_count: f64,
}

pub fn aggregate_word_position(
    table: &KeycodeTable,
    entries: &[BigramEntry],
    vial_protocol: Option<i32>,
) -> WordPositionAggregate {
    let table = table.with_protocol(vial_protocol);
    let mut out = WordPositionAggregate::default();
    for entry in entries {
        let Some((prev, curr)) = parse_bigram_id(&entry.ngram_id) else { continue };
        let total = match classify_word_position(&table, prev, curr, vial_protocol.is_some()) {
            WordPosition::Excluded => {
                out.excluded_count += entry.count;
                continue;
            }
            WordPosition::Initiation => &mut out.initiation,
            WordPosition::InWord => &mut out.in_word,
        };
        total.add(entry.count, &entry.hist);
    }
    out
}

/// The hand-usage classes of the in-word pairs, as the paper's hand figures
/// leave out word initiation. A pair ending a word is left out too: the
/// space is a thumb key, which would weigh one hand.
pub fn aggregate_in_word_bigram_classes(
    table: &KeycodeTable,
    entries: &[BigramEntry],
    fingers: &KeycodeFingers,
    vial_protocol: Option<i32>,
) -> ClassAggregate {
    let table = table.with_protocol(vial_protocol);
    let in_word = |prev, curr| {
        classify_word_position(&table, prev, curr, vial_protocol.is_some()) == WordPosition::InWord
    };
    aggregate_bigram_classes(entries, fingers, Some(&in_word))
}
