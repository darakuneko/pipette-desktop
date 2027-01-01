// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading persisted results: a malformed optional property is dropped
//! instead of the whole result.

use pipette_js_json::{Object, Value};

use crate::results::TypingTestResult;
use crate::value;
use crate::weak_spot::settings::sanitize_snapshot;

/// A whole number of 0 or more.
pub fn is_non_neg_int(value: &Value) -> bool {
    matches!(value, Value::Number(n) if n.is_finite() && n.fract() == 0.0 && *n >= 0.0)
}

/// Whether a value has the properties every result has.
pub fn is_valid_typing_test_result(item: &Value) -> bool {
    matches!(value::get(item, "date"), Some(Value::String(_)))
        && matches!(value::get(item, "wpm"), Some(Value::Number(_)))
        && matches!(value::get(item, "accuracy"), Some(Value::Number(_)))
}

fn sanitize_mistakes(raw: Option<&Value>) -> Option<Value> {
    let object = raw?.as_object()?;
    if object.is_empty() {
        return None;
    }
    let mut out = Object::new();
    for (key, count) in object.iter() {
        if !matches!(count, Value::Number(n) if n.is_finite()) {
            return None;
        }
        // Assigning a number to `__proto__` adds no property.
        if key.as_str() != Some("__proto__") {
            out.insert(key.clone(), count.clone());
        }
    }
    Some(Value::Object(out))
}

fn positive_int(value: Option<&Value>) -> bool {
    value.is_some_and(|v| is_non_neg_int(v) && matches!(v, Value::Number(n) if *n > 0.0))
}

/// The properties of a group that stands or falls together, or nothing.
fn group(object: &Object, keys: &[&str], valid: bool) -> Vec<Option<Value>> {
    keys.iter().map(|k| valid.then(|| object.get(k).cloned()).flatten()).collect()
}

/// The result with its malformed optional properties removed. The other
/// properties and their order are kept.
pub fn sanitize_typing_test_result(result: &TypingTestResult) -> TypingTestResult {
    const KSPC: [&str; 2] = ["kspcKeystrokes", "kspcChars"];
    const HOLD: [&str; 2] = ["holdSumMs", "holdSamples"];
    const ERRORS: [&str; 4] = ["errorSubstitutions", "errorOmissions", "errorInsertions", "errorTargetChars"];
    let object = &result.0;
    let get = |k| object.get(k);
    let non_neg = |k| get(k).is_some_and(is_non_neg_int);

    let kspc_ok = non_neg(KSPC[0]) && positive_int(get(KSPC[1]));
    let hold_ok = matches!(get(HOLD[0]), Some(Value::Number(n)) if n.is_finite() && *n >= 0.0)
        && positive_int(get(HOLD[1]));
    let errors_ok =
        non_neg(ERRORS[0]) && non_neg(ERRORS[1]) && non_neg(ERRORS[2]) && positive_int(get(ERRORS[3]));
    let weak = matches!(get("weakSpotTrainingMode"), Some(Value::Bool(true)));

    let mut replaced: Vec<(&str, Option<Value>)> = vec![("mistakes", sanitize_mistakes(get("mistakes")))];
    replaced.extend(KSPC.iter().copied().zip(group(object, &KSPC, kspc_ok)));
    replaced.extend(HOLD.iter().copied().zip(group(object, &HOLD, hold_ok)));
    replaced.extend(ERRORS.iter().copied().zip(group(object, &ERRORS, errors_ok)));
    replaced.push(("weakSpotTrainingMode", weak.then_some(Value::Bool(true))));
    let snapshot = weak.then(|| get("weakSpotSettings").and_then(sanitize_snapshot)).flatten();
    replaced.push(("weakSpotSettings", snapshot));

    let mut out = result.clone();
    for (key, value) in replaced {
        match value {
            Some(value) => {
                out.0.insert(key, value);
            }
            None => {
                out.0.remove(key);
            }
        }
    }
    out
}
