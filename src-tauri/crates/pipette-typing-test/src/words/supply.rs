// SPDX-License-Identifier: GPL-2.0-or-later
//! The words a config and language give a run, and the refills of a
//! time-bounded run.

use pipette_js_json::JsString;

use crate::config::{Mode, Quote, TatoebaPattern, TypingTestConfig};
use crate::entropy::Entropy;
use crate::words::generator::{EmptyWordList, GenerateOptions, generate_words};
use crate::words::library::TextLibrary;
use crate::words::quote::{quote_to_words, select_quote};
use crate::words::tatoeba::{TatoebaPack, tatoeba_run};
use crate::words::weighting::WeakSpotBiasProfile;

pub const TIME_MODE_BATCH_SIZE: usize = 60;
const TIME_MODE_EXTEND_THRESHOLD: usize = 10;
/// The sentences of each batch of the tatoeba Time pattern.
pub const TATOEBA_TIME_BATCH_SIZE: usize = 20;

/// The words of a run and what goes with them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WordsForConfig {
    pub words: Vec<JsString>,
    pub quote: Option<Quote>,
    /// The words that end a line.
    pub line_breaks: Vec<usize>,
    /// The leading whitespace of each line of an imported text.
    pub line_indents: Vec<JsString>,
    /// Whether an imported text is kana only; false for the other modes.
    pub romaji_capable: bool,
    /// The last sampled word before decoration (words and time).
    pub last_raw_word: Option<JsString>,
}

/// The loop count of a word count that may not be whole.
fn count_of(n: f64) -> usize {
    n.ceil().max(0.0) as usize
}

/// Builds the words of a new run from what is loaded: an imported text or a
/// sentence pack that is not there gives no words, a word language that is
/// not there gives english ones.
pub fn create_words_for_config(
    config: &TypingTestConfig,
    language: &str,
    profile: Option<&WeakSpotBiasProfile>,
    library: &TextLibrary,
    entropy: &mut dyn Entropy,
) -> Result<WordsForConfig, EmptyWordList> {
    let count = match &config.mode {
        Mode::Quote { quote_length } => {
            let quote = select_quote(*quote_length, entropy);
            let words = quote_to_words(&quote);
            return Ok(WordsForConfig { words, quote: Some(quote), ..WordsForConfig::default() });
        }
        Mode::FileImport { text_id } => {
            let Some(data) = library.file_import(text_id) else { return Ok(WordsForConfig::default()) };
            return Ok(WordsForConfig {
                quote: Some(Quote::shell(&data.words, data.name.clone())),
                words: data.words.clone(),
                line_breaks: data.line_breaks.clone(),
                line_indents: data.indents.clone(),
                romaji_capable: data.romaji_capable,
                last_raw_word: None,
            });
        }
        Mode::Tatoeba { language, pattern, line_count, .. } => {
            let count = match pattern {
                TatoebaPattern::Time => TATOEBA_TIME_BATCH_SIZE,
                TatoebaPattern::Lines => count_of(*line_count),
            };
            let Some(pack) = library.tatoeba_pack(language) else { return Ok(WordsForConfig::default()) };
            return Ok(tatoeba_words(&pack, count, entropy));
        }
        Mode::Words { word_count } => count_of(*word_count),
        Mode::Time { .. } => TIME_MODE_BATCH_SIZE,
    };
    let generated = generate_words(
        &library.language_or_english(language),
        count,
        options(config),
        profile,
        None,
        entropy,
    )?;
    Ok(WordsForConfig {
        words: generated.words,
        last_raw_word: generated.last_raw_word,
        ..WordsForConfig::default()
    })
}

fn options(config: &TypingTestConfig) -> GenerateOptions {
    GenerateOptions { punctuation: config.punctuation, numbers: config.numbers }
}

fn tatoeba_words(pack: &TatoebaPack, count: usize, entropy: &mut dyn Entropy) -> WordsForConfig {
    let run = tatoeba_run(pack, count, entropy);
    WordsForConfig {
        words: run.words,
        quote: Some(run.quote),
        line_breaks: run.line_breaks,
        ..WordsForConfig::default()
    }
}

/// The words added to a time-bounded run.
#[derive(Debug, Clone, PartialEq)]
pub struct WordsRefill {
    pub words: Vec<JsString>,
    /// New line ends, as indexes into the whole word list.
    pub line_breaks: Vec<usize>,
    pub last_raw_word: Option<JsString>,
}

/// The next batch of a time-bounded run whose untyped words run low. `words`
/// of the result are only the new ones. `seed_last_word` is the last word
/// sampled before decoration.
#[expect(clippy::too_many_arguments)]
pub fn refill_time_mode_words(
    word_count: usize,
    next_index: usize,
    config: &TypingTestConfig,
    language: &str,
    profile: Option<&WeakSpotBiasProfile>,
    seed_last_word: Option<&JsString>,
    library: &TextLibrary,
    entropy: &mut dyn Entropy,
) -> Option<WordsRefill> {
    if word_count.saturating_sub(next_index) >= TIME_MODE_EXTEND_THRESHOLD {
        return None;
    }
    match &config.mode {
        Mode::Tatoeba { language, pattern: TatoebaPattern::Time, .. } => {
            let pack = library.tatoeba_pack(language)?;
            let run = tatoeba_run(&pack, TATOEBA_TIME_BATCH_SIZE, entropy);
            if run.words.is_empty() {
                return None;
            }
            // The last sentence of the list has no line end yet.
            let mut line_breaks = vec![word_count.saturating_sub(1)];
            line_breaks.extend(run.line_breaks.iter().map(|b| b + word_count));
            Some(WordsRefill { words: run.words, line_breaks, last_raw_word: None })
        }
        Mode::Time { .. } => {
            let generated = generate_words(
                &library.language_or_english(language),
                TIME_MODE_BATCH_SIZE,
                options(config),
                profile,
                seed_last_word,
                entropy,
            )
            .ok()?;
            Some(WordsRefill {
                words: generated.words,
                line_breaks: Vec::new(),
                last_raw_word: generated.last_raw_word,
            })
        }
        _ => None,
    }
}
