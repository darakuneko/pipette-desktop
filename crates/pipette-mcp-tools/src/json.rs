// SPDX-License-Identifier: GPL-2.0-or-later
//! The values of an answer, written as `JSON.stringify` writes them: a whole
//! number has no decimal point and a number that is not finite is `null`.

use pipette_stats::js;
use serde_json::{Number, Value};

/// `Number.MAX_SAFE_INTEGER`.
const MAX_SAFE: f64 = 9_007_199_254_740_991.0;

pub(crate) fn num(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() <= MAX_SAFE {
        return Value::from(n as i64);
    }
    Number::from_f64(n).map_or(Value::Null, Value::Number)
}

pub(crate) fn opt(n: Option<f64>) -> Value {
    n.map_or(Value::Null, num)
}

/// A ratio or a rate, with four decimals (`digits`) to keep an answer short.
pub(crate) fn round(n: Option<f64>, digits: i32) -> Value {
    let Some(n) = n.filter(|n| n.is_finite()) else { return Value::Null };
    let scale = 10f64.powi(digits);
    num(js::round(n * scale) / scale)
}

/// A stored or device value as an answer carries it.
pub(crate) fn from_js(value: &pipette_js_json::Value) -> Value {
    serde_json::from_str(&pipette_js_json::stringify(value)).unwrap_or(Value::Null)
}

/// An argument as the stores and the queries take it.
pub(crate) fn to_js(value: &Value) -> pipette_js_json::Value {
    pipette_js_json::parse(&value.to_string()).unwrap_or(pipette_js_json::Value::Null)
}
