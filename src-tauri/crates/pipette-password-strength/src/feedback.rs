// SPDX-License-Identifier: GPL-2.0-or-later
//! What is said about a password that is too weak: the warning and the
//! suggestions of its longest reading, in zxcvbn-ts's English.

use crate::data::Data;
use crate::matching::{Kind, Match, Word};
use crate::text;

const STRAIGHT_ROW: &str = "Straight rows of keys on your keyboard are easy to guess.";
const KEY_PATTERN: &str = "Short keyboard patterns are easy to guess.";
const SIMPLE_REPEAT: &str = "Repeated characters like \"aaa\" are easy to guess.";
const EXTENDED_REPEAT: &str = "Repeated character patterns like \"abcabcabc\" are easy to guess.";
const SEQUENCES: &str = "Common character sequences like \"abc\" are easy to guess.";
const RECENT_YEARS: &str = "Recent years are easy to guess.";
const DATES: &str = "Dates are easy to guess.";
const TOP_TEN: &str = "This is a heavily used password.";
const TOP_HUNDRED: &str = "This is a frequently used password.";
const COMMON: &str = "This is a commonly used password.";
const SIMILAR_TO_COMMON: &str = "This is similar to a commonly used password.";
const WORD_BY_ITSELF: &str = "Single words are easy to guess.";
const NAMES_BY_THEMSELVES: &str = "Single names or surnames are easy to guess.";
const COMMON_NAMES: &str = "Common names and surnames are easy to guess.";

const L33T: &str = "Avoid predictable letter substitutions like '@' for 'a'.";
const REVERSE_WORDS: &str = "Avoid reversed spellings of common words.";
const ALL_UPPERCASE: &str = "Capitalize some, but not all letters.";
const CAPITALIZATION: &str = "Capitalize more than the first letter.";
const AVOID_DATES: &str = "Avoid dates and years that are associated with you.";
const AVOID_RECENT_YEARS: &str = "Avoid recent years.";
const AVOID_ASSOCIATED_YEARS: &str = "Avoid years that are associated with you.";
const AVOID_SEQUENCES: &str = "Avoid common character sequences.";
const AVOID_REPEATED: &str = "Avoid repeated words and characters.";
const LONGER_PATTERN: &str = "Use longer keyboard patterns and change typing direction multiple times.";
const ANOTHER_WORD: &str = "Add more words that are less common.";
const USE_WORDS: &str = "Use multiple words, but avoid common phrases.";

/// A warning, if any, and suggestions.
type Advice = (Option<&'static str>, Vec<&'static str>);

fn of_word(data: &Data, token: &[u16], word: &Word, guesses_small: bool, alone: bool) -> Advice {
    let name = data.lists.get(usize::from(word.list)).map_or("", |list| list.name.as_str());
    let warning = if name.contains("passwords") {
        if alone && word.substitutions.is_none() && !word.reversed {
            Some(match word.rank {
                1..=10 => TOP_TEN,
                11..=100 => TOP_HUNDRED,
                _ => COMMON,
            })
        } else {
            guesses_small.then_some(SIMILAR_TO_COMMON)
        }
    } else if name.contains("wikipedia") {
        alone.then_some(WORD_BY_ITSELF)
    } else if name.contains("names") {
        Some(if alone { NAMES_BY_THEMSELVES } else { COMMON_NAMES })
    } else {
        None
    };

    let mut suggestions = Vec::new();
    let capital_first =
        token.len() > 1 && text::is_upper(token[0]) && !token[1..].iter().any(|unit| text::is_upper(*unit));
    if capital_first {
        suggestions.push(CAPITALIZATION);
    } else if !token.iter().any(|unit| text::is_lower(*unit)) && text::lower(token) != token {
        suggestions.push(ALL_UPPERCASE);
    }
    if word.reversed && token.len() >= 4 {
        suggestions.push(REVERSE_WORDS);
    }
    if word.substitutions.is_some() {
        suggestions.push(L33T);
    }
    (warning, suggestions)
}

/// What the reading `m` calls for, if anything.
fn of_match(data: &Data, password: &[u16], m: &Match, alone: bool, guesses: f64) -> Option<Advice> {
    let token = text::slice(password, m.i, m.j + 1);
    Some(match &m.kind {
        // `Math.log(guesses) / Math.LN10`.
        Kind::Dictionary(word) => {
            of_word(data, token, word, guesses.ln() / std::f64::consts::LN_10 <= 4., alone)
        }
        Kind::Spatial { turns, .. } => {
            (Some(if *turns == 1 { STRAIGHT_ROW } else { KEY_PATTERN }), vec![LONGER_PATTERN])
        }
        Kind::Repeat { single, .. } => {
            (Some(if *single { SIMPLE_REPEAT } else { EXTENDED_REPEAT }), vec![AVOID_REPEATED])
        }
        Kind::Sequence { .. } => (Some(SEQUENCES), vec![AVOID_SEQUENCES]),
        Kind::RecentYear => (Some(RECENT_YEARS), vec![AVOID_RECENT_YEARS, AVOID_ASSOCIATED_YEARS]),
        Kind::Date { .. } => (Some(DATES), vec![AVOID_DATES]),
        Kind::WordSequence { words, ascending } => {
            let mut suggestions = vec![if *ascending { AVOID_SEQUENCES } else { ANOTHER_WORD }];
            if *words > 2 {
                suggestions.push(USE_WORDS);
            }
            ((*words >= 3).then_some(SEQUENCES), suggestions)
        }
        Kind::Separator | Kind::Bruteforce => return None,
    })
}

/// The warning, then the suggestions, for the reading `sequence` of a password
/// that scores `score`.
pub fn feedback(data: &Data, score: u8, password: &[u16], sequence: &[Match], year: i64) -> Vec<String> {
    if score > 2 {
        return Vec::new();
    }
    // The first of the longest readings.
    let Some(longest) = sequence.iter().reduce(|best, m| if m.len() > best.len() { m } else { best }) else {
        return Vec::new();
    };
    let guesses = crate::scoring::guesses(data, password, longest, year);
    let (warning, mut suggestions) =
        of_match(data, password, longest, sequence.len() == 1, guesses).unwrap_or_default();
    suggestions.insert(0, ANOTHER_WORD);
    warning.into_iter().chain(suggestions).map(str::to_owned).collect()
}
