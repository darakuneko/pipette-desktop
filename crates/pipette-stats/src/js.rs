// SPDX-License-Identifier: GPL-2.0-or-later
//! JavaScript's number functions where Rust's differ.

/// `Math.round`: halves go toward positive infinity.
pub fn round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// `Math.max` of two numbers: NaN if either is.
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// `Math.min` of two numbers: NaN if either is.
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// The order of a `(a, b) => a - b` comparator. A NaN, which makes that
/// comparator inconsistent, sorts after every number.
pub fn compare(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()))
}

/// `String(n)`, as a template literal writes a number.
pub fn number(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_owned();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let mut out = String::new();
    pipette_js_json::write_number(&mut out, n);
    out
}

/// `n.toFixed(digits)`: the nearest decimal, an exact half going away from
/// zero (Rust's formatting rounds it to even).
pub fn to_fixed(n: f64, digits: usize) -> String {
    if !n.is_finite() || n.abs() >= 1e21 {
        return number(n);
    }
    let magnitude = n.abs();
    // The value is halfway between two decimals of `digits` places exactly
    // when it is an odd multiple of 2^-(digits + 1).
    let scaled = magnitude * 2f64.powi(i32::try_from(digits).unwrap_or(i32::MAX - 1) + 1);
    let tie = scaled.is_finite() && scaled.fract() == 0.0 && scaled % 2.0 == 1.0;
    let rounded = if tie { f64::from_bits(magnitude.to_bits() + 1) } else { magnitude };
    let sign = if n < 0.0 { "-" } else { "" };
    format!("{sign}{rounded:.digits$}")
}
