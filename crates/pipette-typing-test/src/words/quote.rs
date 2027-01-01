// SPDX-License-Identifier: GPL-3.0-or-later
// Based on Monkeytype (https://github.com/monkeytypegame/monkeytype)
//! The bundled english quotes.

use std::sync::LazyLock;

use pipette_entry_store::is_js_whitespace;
use pipette_js_json::{JsString, Value};

use crate::config::{Quote, QuoteLength};
use crate::entropy::{Entropy, random_index};

const QUOTES_JSON: &str = include_str!("../../data/english-quotes.json");

/// The bundled quotes, in the file's order.
pub fn quotes() -> &'static [Quote] {
    static QUOTES: LazyLock<Vec<Quote>> = LazyLock::new(|| match pipette_js_json::parse(QUOTES_JSON) {
        Ok(Value::Array(items)) => items.iter().filter_map(Quote::from_value).collect(),
        _ => Vec::new(),
    });
    &QUOTES
}

fn length_range(length: QuoteLength) -> (f64, f64) {
    match length {
        QuoteLength::Short => (0.0, 100.0),
        QuoteLength::Medium => (101.0, 300.0),
        QuoteLength::Long => (301.0, f64::INFINITY),
        QuoteLength::All => (0.0, f64::INFINITY),
    }
}

/// A random quote of that length, or of any length when there is none.
pub fn select_quote(length: QuoteLength, entropy: &mut dyn Entropy) -> Quote {
    let all = quotes();
    let (min, max) = length_range(length);
    let filtered: Vec<&Quote> = all.iter().filter(|q| q.length >= min && q.length <= max).collect();
    let picked = if filtered.is_empty() {
        all.get(random_index(entropy, all.len()))
    } else {
        filtered.get(random_index(entropy, filtered.len())).copied()
    };
    picked.cloned().unwrap_or_else(|| Quote { id: 0.0, text: "".into(), source: "".into(), length: 0.0 })
}

/// Whether a code unit can be typed: letters, digits and the US ANSI
/// symbols.
fn is_typeable(unit: u16) -> bool {
    u8::try_from(unit)
        .is_ok_and(|b| b.is_ascii_alphanumeric() || b" .,;'-/!?:\"()@#$%^&*_+=[]{}|\\`~<>".contains(&b))
}

/// The words of a quote without the characters that cannot be typed.
pub fn quote_to_words(quote: &Quote) -> Vec<JsString> {
    quote
        .text
        .utf16_units()
        .split(|&unit| is_js_whitespace(unit))
        .map(|word| word.iter().copied().filter(|&unit| is_typeable(unit)).collect::<Vec<u16>>())
        .filter(|word| !word.is_empty())
        .map(JsString::from_utf16)
        .collect()
}
