// SPDX-License-Identifier: GPL-2.0-or-later
//! Scoring words for Weak Spot Training's biased sampling.

use pipette_js_json::{JsString, Object};

use crate::config::string_enum;
use crate::entropy::Entropy;
use crate::js;
use crate::kana_script::to_hiragana;
use crate::romaji::engine::canonical_romaji_segments;

string_enum!(
    /// The input method a mistake was made with, which decides the tokens
    /// it is counted under.
    WeakSpotInputMethod {
        Direct => "direct",
        Romaji => "romaji",
        Kana => "kana",
    }
);

/// The weak tokens one run is biased toward. It is fixed when the run
/// starts.
#[derive(Debug, Clone, PartialEq)]
pub struct WeakSpotBiasProfile {
    pub input_method: WeakSpotInputMethod,
    /// A number per token.
    pub weights: Object,
    /// The share of draws taken from the weighted pool.
    pub bias_ratio: f64,
}

pub const DEFAULT_WEAK_SPOT_BIAS_RATIO: f64 = 0.6;

/// The most a word's summed weight counts before it is log scaled.
const WEAK_SPOT_SCORE_CAP: f64 = 50.0;

/// A word in the units its mistakes are counted in.
fn tokens_for_word(word: &JsString, method: WeakSpotInputMethod) -> Vec<JsString> {
    match method {
        WeakSpotInputMethod::Direct => js::code_points(word),
        WeakSpotInputMethod::Kana => js::code_points(word)
            .into_iter()
            .map(|c| match c.as_str().and_then(|s| s.chars().next()) {
                Some(point) => to_hiragana(point).to_string().into(),
                None => c,
            })
            .collect(),
        WeakSpotInputMethod::Romaji => {
            canonical_romaji_segments(word).into_iter().map(JsString::from).collect()
        }
    }
}

/// The score of a candidate word: the log of its summed token weights (up to
/// a cap) per token, 0 without a weak token.
pub fn word_weak_spot_score(word: &JsString, profile: &WeakSpotBiasProfile) -> f64 {
    let tokens = tokens_for_word(word, profile.input_method);
    if tokens.is_empty() {
        return 0.0;
    }
    let sum: f64 = tokens
        .iter()
        .map(|t| t.as_str().and_then(|t| profile.weights.get(t)).and_then(js::as_number).unwrap_or(0.0))
        .sum();
    if sum <= 0.0 {
        return 0.0;
    }
    libm::log1p(js::min(sum, WEAK_SPOT_SCORE_CAP)) / tokens.len() as f64
}

/// A random index by weight, given the sum of the weights.
pub fn pick_weighted_index(weights: &[f64], total_weight: f64, entropy: &mut dyn Entropy) -> usize {
    let mut r = entropy.random() * total_weight;
    for (i, weight) in weights.iter().enumerate() {
        r -= weight;
        if r <= 0.0 {
            return i;
        }
    }
    weights.len().saturating_sub(1)
}
