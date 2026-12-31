// SPDX-License-Identifier: GPL-2.0-or-later
//! The JavaScript number and string behaviour that results depend on.
//! Strings are [`JsString`]; lengths, indexes and slices count UTF-16 code
//! units.

use std::cmp::Ordering;
use std::sync::LazyLock;

use icu_collator::CollatorBorrowed;
use icu_collator::options::CollatorOptions;
use pipette_js_json::{JsString, Object, Value};

pub use pipette_stats::js::{max, min, number as number_to_string, round};

/// The order of a `(a, b) => a - b` comparator. A NaN, which makes that
/// comparator inconsistent, sorts after every number.
pub fn cmp_numbers(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()))
}

/// The UTF-16 length, `string.length`.
pub fn len(s: &JsString) -> usize {
    match s.as_str() {
        Some(text) => text.encode_utf16().count(),
        None => s.utf16_units().len(),
    }
}

/// `a + b`.
pub fn concat(a: &JsString, b: &JsString) -> JsString {
    match (a.as_str(), b.as_str()) {
        (Some(a), Some(b)) => {
            let mut out = String::with_capacity(a.len() + b.len());
            out.push_str(a);
            out.push_str(b);
            out.into()
        }
        _ => {
            let mut units = a.utf16_units();
            units.extend(b.utf16_units());
            JsString::from_utf16(units)
        }
    }
}

/// `s.slice(start, end)` for indexes that are not negative.
pub fn slice(s: &JsString, start: usize, end: usize) -> JsString {
    let units = s.utf16_units();
    let end = end.min(units.len());
    let start = start.min(end);
    JsString::from_utf16(units[start..end].to_vec())
}

/// `s[index]`: one code unit, or `None` past the end.
pub fn char_at(s: &JsString, index: usize) -> Option<JsString> {
    s.utf16_units().get(index).map(|&unit| JsString::from_utf16(vec![unit]))
}

/// `[...s]`: one string per code point, a lone surrogate on its own.
pub fn code_points(s: &JsString) -> Vec<JsString> {
    match s.as_str() {
        Some(text) => text.chars().map(|c| JsString::from(c.to_string())).collect(),
        None => char::decode_utf16(s.utf16_units())
            .map(|r| match r {
                Ok(c) => JsString::from(c.to_string()),
                Err(err) => JsString::from_utf16(vec![err.unpaired_surrogate()]),
            })
            .collect(),
    }
}

/// `words.join(separator)`.
pub fn join(words: &[JsString], separator: &str) -> JsString {
    let mut units = Vec::new();
    for (i, word) in words.iter().enumerate() {
        if i > 0 {
            units.extend(separator.encode_utf16());
        }
        units.extend(word.utf16_units());
    }
    JsString::from_utf16(units)
}

/// `a < b` of JavaScript strings: by code unit.
pub fn code_unit_cmp(a: &JsString, b: &JsString) -> Ordering {
    a.utf16_units().cmp(&b.utf16_units())
}

/// `a.localeCompare(b)`: the Unicode collation of the root locale.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    static COLLATOR: LazyLock<Option<CollatorBorrowed<'static>>> =
        LazyLock::new(|| CollatorBorrowed::try_new(Default::default(), CollatorOptions::default()).ok());
    match COLLATOR.as_ref() {
        Some(collator) => collator.compare(a, b),
        None => a.cmp(b),
    }
}

/// `object[key] = (object[key] ?? 0) + add` for an object of numbers.
pub fn add_to(object: &mut Object, key: &JsString, add: f64) {
    let current = match key.as_str() {
        Some(text) => object.get(text).and_then(as_number),
        None => object.iter().find(|(k, _)| *k == key).and_then(|(_, v)| as_number(v)),
    };
    object.insert(key.clone(), Value::Number(current.unwrap_or(0.0) + add));
}

/// The number of a number value.
pub fn as_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => Some(*n),
        _ => None,
    }
}

/// The entries of an object of numbers, in property order. Other values
/// count as NaN.
pub fn number_entries(object: &Object) -> impl Iterator<Item = (&JsString, f64)> {
    object.iter().map(|(key, value)| (key, as_number(value).unwrap_or(f64::NAN)))
}
