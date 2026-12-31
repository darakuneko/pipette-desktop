// SPDX-License-Identifier: GPL-2.0-or-later
//! The JavaScript operators and property reads the file rules are written
//! in, on parsed JSON values. `None` stands for `undefined`.

use pipette_js_json::{JsString, Object, Value};

/// The properties of `value` when it is a plain object (not an array).
pub(crate) fn record(value: Option<&Value>) -> Option<&Object> {
    value.and_then(Value::as_object)
}

/// Whether `typeof value === 'object' && value !== null`.
pub(crate) fn is_object(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Object(_) | Value::Array(_)))
}

pub(crate) fn number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

pub(crate) fn string(value: Option<&Value>) -> Option<&JsString> {
    match value {
        Some(Value::String(s)) => Some(s),
        _ => None,
    }
}

pub(crate) fn boolean(value: Option<&Value>) -> Option<bool> {
    match value {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    }
}

pub(crate) fn array(value: Option<&Value>) -> Option<&Vec<Value>> {
    match value {
        Some(Value::Array(items)) => Some(items),
        _ => None,
    }
}

/// Whether `value ?? fallback` takes the fallback.
pub(crate) fn nullish(value: Option<&Value>) -> bool {
    matches!(value, None | Some(Value::Null))
}

pub(crate) fn truthy(value: Option<&Value>) -> bool {
    value.is_some_and(Value::is_truthy)
}

/// `Number(value)`.
pub(crate) fn to_number(value: Option<&Value>) -> f64 {
    match value {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => *n,
        Some(Value::String(s)) => string_to_number(&s.to_string_lossy()),
        Some(Value::Array(_)) => string_to_number(&pipette_js_json::js_string(value)),
        Some(Value::Object(_)) => f64::NAN,
    }
}

pub(crate) fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// `Number(text)`.
pub(crate) fn string_to_number(text: &str) -> f64 {
    let text = text.trim_matches(is_js_space);
    if text.is_empty() {
        return 0.0;
    }
    for (prefix, radix) in [("0x", 16), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)] {
        if let Some(digits) = text.strip_prefix(prefix) {
            if digits.is_empty() {
                return f64::NAN;
            }
            return digits
                .chars()
                .try_fold(0.0, |acc, c| c.to_digit(radix).map(|d| acc * f64::from(radix) + f64::from(d)))
                .unwrap_or(f64::NAN);
        }
    }
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if unsigned == "Infinity" {
        return if text.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    // Rust also reads "inf" and "nan", which JavaScript does not.
    if !unsigned.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-')) {
        return f64::NAN;
    }
    text.parse().unwrap_or(f64::NAN)
}

/// `ToUint32`.
pub(crate) fn to_uint32(n: f64) -> u32 {
    if !n.is_finite() {
        return 0;
    }
    // The remainder is exact and below 2^32, so the cast keeps every bit.
    n.trunc().rem_euclid(4_294_967_296.0) as u32
}

/// `ToInt32`, the conversion of the bit operators.
pub(crate) fn to_int32(n: f64) -> i32 {
    to_uint32(n) as i32
}

/// What a `Uint8Array` element holds after `value` is stored in it.
pub(crate) fn to_byte(n: f64) -> u8 {
    to_uint32(n) as u8
}

/// What the two bytes of a 16-bit protocol field hold.
pub(crate) fn to_word(value: Option<&Value>) -> u16 {
    to_uint32(to_number(value)) as u16
}

/// `Math.round`.
pub(crate) fn round(n: f64) -> f64 {
    let floor = n.floor();
    if n - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// `Number.isInteger`.
pub(crate) fn is_integer(n: f64) -> bool {
    n.is_finite() && n.fract() == 0.0
}

/// `Object.entries(value)`; `None` for `undefined` and `null`, where it
/// throws.
pub(crate) fn entries(value: Option<&Value>) -> Option<Vec<(JsString, Value)>> {
    let indexed = |items: &mut dyn Iterator<Item = Value>| {
        items.enumerate().map(|(i, v)| (JsString::from(i.to_string()), v)).collect()
    };
    match value {
        None | Some(Value::Null) => None,
        Some(Value::Object(object)) => Some(object.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
        Some(Value::Array(items)) => Some(indexed(&mut items.iter().cloned())),
        Some(Value::String(s)) => Some(indexed(
            &mut s.utf16_units().into_iter().map(|u| Value::String(JsString::from_utf16(vec![u]))),
        )),
        Some(Value::Bool(_) | Value::Number(_)) => Some(Vec::new()),
    }
}

/// `value.length` of an array or a string; 0 for what has none, as a loop up
/// to `value.length` then does nothing. `None` for `undefined` and `null`.
pub(crate) fn length(value: Option<&Value>) -> Option<usize> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::Array(items)) => Some(items.len()),
        Some(Value::String(s)) => Some(s.utf16_units().len()),
        Some(_) => Some(0),
    }
}

/// `value[index]` of an array or a string.
pub(crate) fn element(value: Option<&Value>, index: usize) -> Option<Value> {
    match value {
        Some(Value::Array(items)) => items.get(index).cloned(),
        Some(Value::String(s)) => {
            s.utf16_units().get(index).map(|&u| Value::String(JsString::from_utf16(vec![u])))
        }
        Some(Value::Object(object)) => object.get(&index.to_string()).cloned(),
        _ => None,
    }
}

/// `value[key]`, for the named properties of an object.
pub(crate) fn property<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    record(value).and_then(|object| object.get(key))
}

/// An object with these properties in this order; an `undefined` one is left
/// out, as `JSON.stringify` leaves it out.
pub(crate) fn object<const N: usize>(properties: [(&str, Option<Value>); N]) -> Object {
    let mut object = Object::with_capacity(N);
    for (key, value) in properties {
        if let Some(value) = value {
            object.insert(key, value);
        }
    }
    object
}

pub(crate) fn num(n: f64) -> Value {
    Value::Number(n)
}

pub(crate) fn text(s: &str) -> Value {
    Value::String(s.into())
}

/// `JSON.stringify(value, null, 2)`.
pub(crate) fn pretty(value: &Value) -> String {
    pipette_js_json::stringify_with_gap(value, "  ")
}
