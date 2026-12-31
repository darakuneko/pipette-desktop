// SPDX-License-Identifier: GPL-2.0-or-later
//! Tatoeba sentence packs: a run samples sentences and shows each on its
//! own line.

use pipette_js_json::{JsString, Value};
use pipette_typing_text::{MAX_WORDS, parse_file_import_text};

use crate::config::Quote;
use crate::entropy::{Entropy, random_index};
use crate::js;
use crate::value;

/// The sentences of a run that names no count.
pub const TATOEBA_SENTENCE_COUNT: usize = 5;

/// A downloaded pack: `words` are whole sentences.
#[derive(Debug, Clone, PartialEq)]
pub struct TatoebaPack {
    pub name: JsString,
    pub words: Vec<JsString>,
}

impl TatoebaPack {
    /// `{name, words}` with string words only.
    pub fn from_value(data: &Value) -> Option<Self> {
        let name = value::get_string(data, "name")?;
        let items = value::get_array(data, "words")?;
        let words = value::strings(items);
        (words.len() == items.len()).then_some(Self { name, words })
    }
}

/// A sampled batch of sentences.
#[derive(Debug, Clone, PartialEq)]
pub struct TatoebaRun {
    pub words: Vec<JsString>,
    pub line_breaks: Vec<usize>,
    pub quote: Quote,
}

/// `count` sentences without an immediate repeat.
fn sample_sentences(list: &[JsString], count: usize, entropy: &mut dyn Entropy) -> Vec<JsString> {
    if list.len() <= count {
        return list.to_vec();
    }
    let mut result = Vec::with_capacity(count);
    let mut last = usize::MAX;
    for _ in 0..count {
        let mut index = random_index(entropy, list.len());
        let mut attempts = 0;
        while index == last && attempts < 100 {
            index = random_index(entropy, list.len());
            attempts += 1;
        }
        result.extend(list.get(index).cloned());
        last = index;
    }
    result
}

/// Samples sentences and splits them into the words and lines of a run.
pub fn tatoeba_run(pack: &TatoebaPack, count: usize, entropy: &mut dyn Entropy) -> TatoebaRun {
    let sentences = sample_sentences(&pack.words, count, entropy);
    let units = js::join(&sentences, "\n").utf16_units();
    let parsed = parse_file_import_text(&units, MAX_WORDS);
    let words: Vec<JsString> = parsed.words.iter().map(|w| JsString::from_utf16(w.to_vec())).collect();
    let quote = Quote::shell(&words, pack.name.clone());
    TatoebaRun { words, line_breaks: parsed.line_breaks, quote }
}
