// SPDX-License-Identifier: GPL-2.0-or-later
//! The JavaScript number and string operations whose results differ from
//! Rust's.

use pipette_js_json::Value;

/// `Math.min(a, b)`: NaN when either is NaN.
pub(crate) fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `Math.max(a, b)`: NaN when either is NaN.
pub(crate) fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b || (a == b && b.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `Math.sign(n)`: zero and NaN are returned as they are.
pub(crate) fn sign(n: f64) -> f64 {
    if n > 0.0 {
        1.0
    } else if n < 0.0 {
        -1.0
    } else {
        n
    }
}

/// The order of an `(a, b) => a - b` sort for numbers. NaN goes last, so the
/// order stays total.
pub(crate) fn compare(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()))
}

/// `String(n)`.
pub(crate) fn number_to_string(n: f64) -> String {
    if n.is_finite() {
        let mut out = String::new();
        pipette_js_json::write_number(&mut out, n);
        out
    } else if n.is_nan() {
        "NaN".to_owned()
    } else if n > 0.0 {
        "Infinity".to_owned()
    } else {
        "-Infinity".to_owned()
    }
}

/// The characters `String.prototype.trim` and `parseInt` skip.
fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// `parseInt(text, 10)`.
pub(crate) fn parse_int(text: &str) -> f64 {
    let text = text.trim_start_matches(is_whitespace);
    let (negative, text) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let end = text.bytes().position(|b| !b.is_ascii_digit()).unwrap_or(text.len());
    let value = text[..end].parse::<f64>().unwrap_or(f64::NAN);
    if negative { -value } else { value }
}

/// `Number(value)` for a JSON value. Arrays and objects give NaN.
pub(crate) fn to_number(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => *n,
        Value::String(s) => {
            let text = s.to_string_lossy();
            let text = text.trim_matches(is_whitespace);
            match text {
                "" => 0.0,
                "Infinity" | "+Infinity" => f64::INFINITY,
                "-Infinity" => f64::NEG_INFINITY,
                _ if text.bytes().all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b)) => {
                    text.parse().unwrap_or(f64::NAN)
                }
                _ => f64::NAN,
            }
        }
        Value::Array(_) | Value::Object(_) => f64::NAN,
    }
}
