// SPDX-License-Identifier: GPL-3.0-or-later
// Based on Monkeytype (https://github.com/monkeytypegame/monkeytype)
//! Sampling words and adding punctuation and numbers. The order of the
//! random draws is fixed: a sequence of draws gives one word list.

use pipette_js_json::JsString;

use crate::entropy::{Entropy, random_index, random_int};
use crate::js;
use crate::words::weighting::{WeakSpotBiasProfile, pick_weighted_index, word_weak_spot_score};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GenerateOptions {
    pub punctuation: bool,
    pub numbers: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedWords {
    pub words: Vec<JsString>,
    /// The last sampled word before numbers and punctuation were added: what
    /// the next batch must not start with. `None` when no word was asked.
    pub last_raw_word: Option<JsString>,
}

/// A word list without words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("Word list is empty")]
pub struct EmptyWordList;

/// `count` words of `list` without an immediate repeat (within 100 tries),
/// the first one also not `seed_last_word`.
fn sample_words(
    list: &[JsString],
    count: usize,
    profile: Option<&WeakSpotBiasProfile>,
    seed_last_word: Option<&JsString>,
    entropy: &mut dyn Entropy,
) -> Result<Vec<JsString>, EmptyWordList> {
    let first = list.first().ok_or(EmptyWordList)?;
    if list.len() == 1 {
        return Ok(vec![first.clone(); count]);
    }

    let weights: Vec<f64> =
        profile.map(|p| list.iter().map(|w| word_weak_spot_score(w, p)).collect()).unwrap_or_default();
    let total: f64 = weights.iter().fold(0.0, |a, b| a + b);
    let bias_ratio = profile.filter(|_| total > 0.0).map(|p| p.bias_ratio);

    let empty = JsString::from("");
    let mut last = seed_last_word.unwrap_or(&empty);
    let mut result: Vec<&JsString> = Vec::with_capacity(count);
    for _ in 0..count {
        let biased = bias_ratio.is_some_and(|ratio| entropy.random() < ratio);
        let mut attempts = 0;
        let word = loop {
            let index = if biased {
                pick_weighted_index(&weights, total, entropy)
            } else {
                random_index(entropy, list.len())
            };
            let word = list.get(index).unwrap_or(first);
            attempts += 1;
            if word != last || attempts >= 100 {
                break word;
            }
        };
        result.push(word);
        last = word;
    }
    Ok(result.into_iter().cloned().collect())
}

/// `word` without trailing `.,;`, then `punctuation`.
fn append_punctuation(word: &JsString, punctuation: &str) -> JsString {
    let mut units = word.utf16_units();
    while units.last().is_some_and(|&u| b".,;".iter().any(|&b| u == u16::from(b))) {
        units.pop();
    }
    units.extend(punctuation.encode_utf16());
    JsString::from_utf16(units)
}

/// The first code unit in upper case.
pub(crate) fn capitalize(word: &JsString) -> JsString {
    let units = word.utf16_units();
    let Some((&first, rest)) = units.split_first() else { return word.clone() };
    // Half of a surrogate pair has no upper case.
    let Some(c) = char::from_u32(u32::from(first)) else { return word.clone() };
    let mut out: Vec<u16> = c.to_uppercase().collect::<String>().encode_utf16().collect();
    out.extend_from_slice(rest);
    JsString::from_utf16(out)
}

fn random_sentence_end(entropy: &mut dyn Entropy) -> &'static str {
    let r = entropy.random();
    if r < 0.8 {
        "."
    } else if r < 0.9 {
        "?"
    } else {
        "!"
    }
}

/// Capital letters, commas and sentence ends.
pub fn inject_punctuation(words: &[JsString], entropy: &mut dyn Entropy) -> Vec<JsString> {
    let mut result = words.to_vec();
    let mut sentence_length = random_int(entropy, 5.0, 8.0);
    let mut since_period = 0.0;
    let mut capitalize_next = true;
    let len = result.len();
    for (i, word) in result.iter_mut().enumerate() {
        if capitalize_next {
            *word = capitalize(word);
            capitalize_next = false;
        }
        since_period += 1.0;
        if i + 1 == len {
            *word = append_punctuation(word, ".");
            break;
        }
        if since_period >= sentence_length {
            *word = append_punctuation(word, random_sentence_end(entropy));
            capitalize_next = true;
            since_period = 0.0;
            sentence_length = random_int(entropy, 5.0, 8.0);
        } else if entropy.random() < 0.2 {
            *word = append_punctuation(word, ",");
        }
    }
    result
}

/// Replaces about one word in ten with a number of 1 to 4 digits.
pub fn inject_numbers(words: &[JsString], entropy: &mut dyn Entropy) -> Vec<JsString> {
    words
        .iter()
        .map(|word| {
            if entropy.random() < 0.1 {
                let digits = random_int(entropy, 1.0, 4.0);
                let min = libm::pow(10.0, digits - 1.0);
                let max = libm::pow(10.0, digits) - 1.0;
                js::number_to_string(random_int(entropy, min, max)).into()
            } else {
                word.clone()
            }
        })
        .collect()
}

/// `count` words of `list` with the options applied.
pub fn generate_words(
    list: &[JsString],
    count: usize,
    options: GenerateOptions,
    profile: Option<&WeakSpotBiasProfile>,
    seed_last_word: Option<&JsString>,
    entropy: &mut dyn Entropy,
) -> Result<GeneratedWords, EmptyWordList> {
    let raw = sample_words(list, count, profile, seed_last_word, entropy)?;
    let last_raw_word = raw.last().cloned();
    let mut words = raw;
    if options.numbers {
        words = inject_numbers(&words, entropy);
    }
    if options.punctuation {
        words = inject_punctuation(&words, entropy);
    }
    Ok(GeneratedWords { words, last_raw_word })
}
