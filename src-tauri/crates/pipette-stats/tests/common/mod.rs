// SPDX-License-Identifier: GPL-2.0-or-later
//! Loading the recorded fixtures and comparing results with them.

#![allow(dead_code, clippy::unwrap_used)]

use serde::Serialize;
use serde_json::{Value, json};

pub fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

pub fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

pub fn num(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

/// A number as JSON text held it: `null` stands for NaN or an infinity.
pub fn num_or_nan(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

/// Where `actual` first differs from `expected`. Numbers compare as f64 and
/// a property that is absent equals `null`.
pub fn difference(expected: &Value, actual: &Value, at: &str) -> Option<String> {
    match (expected, actual) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64() != b.as_f64()).then(|| format!("{at}: {a} != {b}"))
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!("{at}: length {} != {}\n{expected}\n{actual}", a.len(), b.len()));
            }
            a.iter().zip(b).enumerate().find_map(|(i, (a, b))| difference(a, b, &format!("{at}[{i}]")))
        }
        (Value::Object(a), Value::Object(b)) => a.keys().chain(b.keys()).find_map(|key| {
            let get = |o: &serde_json::Map<String, Value>| o.get(key).cloned().unwrap_or(Value::Null);
            difference(&get(a), &get(b), &format!("{at}.{key}"))
        }),
        _ => (expected != actual).then(|| format!("{at}: {expected} != {actual}")),
    }
}

#[track_caller]
pub fn check(expected: &Value, actual: impl Serialize, context: impl std::fmt::Display) {
    let actual = json!(actual);
    if let Some(found) = difference(expected, &actual, "$") {
        panic!("{context}: {found}");
    }
}
