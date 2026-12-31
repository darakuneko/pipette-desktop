// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading and building the JSON values of configs, results and run logs.

use pipette_js_json::{JsString, Object, Value};

use crate::js;

pub(crate) fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object().and_then(|object| object.get(key))
}

pub(crate) fn get_f64(value: &Value, key: &str) -> Option<f64> {
    get(value, key).and_then(js::as_number)
}

pub(crate) fn get_usize(value: &Value, key: &str) -> Option<usize> {
    get_f64(value, key).filter(|n| *n >= 0.0).map(|n| n as usize)
}

pub(crate) fn get_bool(value: &Value, key: &str) -> Option<bool> {
    match get(value, key) {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    }
}

pub(crate) fn get_string(value: &Value, key: &str) -> Option<JsString> {
    match get(value, key) {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

pub(crate) fn get_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    get(value, key).and_then(Value::as_str)
}

pub(crate) fn get_array<'a>(value: &'a Value, key: &str) -> Option<&'a [Value]> {
    match get(value, key) {
        Some(Value::Array(items)) => Some(items),
        _ => None,
    }
}

pub(crate) fn strings(items: &[Value]) -> Vec<JsString> {
    items
        .iter()
        .filter_map(|item| match item {
            Value::String(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

pub(crate) fn string_array(words: &[JsString]) -> Value {
    Value::Array(words.iter().cloned().map(Value::String).collect())
}

pub(crate) fn number_array(numbers: impl IntoIterator<Item = f64>) -> Value {
    Value::Array(numbers.into_iter().map(Value::Number).collect())
}

pub(crate) fn index_array<'a>(indexes: impl IntoIterator<Item = &'a usize>) -> Value {
    number_array(indexes.into_iter().map(|&i| i as f64))
}

/// Builds an object in the order of the calls, leaving out the properties
/// that are `undefined`, as `JSON.stringify` does.
#[derive(Default)]
pub(crate) struct ObjectBuilder(Object);

impl ObjectBuilder {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn set(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key, value.into());
        self
    }

    pub(crate) fn number(self, key: &str, value: f64) -> Self {
        self.set(key, Value::Number(value))
    }

    pub(crate) fn index(self, key: &str, value: usize) -> Self {
        self.number(key, value as f64)
    }

    pub(crate) fn string(self, key: &str, value: &JsString) -> Self {
        self.set(key, Value::String(value.clone()))
    }

    pub(crate) fn opt(self, key: &str, value: Option<impl Into<Value>>) -> Self {
        match value {
            Some(value) => self.set(key, value.into()),
            None => self,
        }
    }

    pub(crate) fn opt_number(self, key: &str, value: Option<f64>) -> Self {
        self.opt(key, value.map(Value::Number))
    }

    pub(crate) fn opt_string(self, key: &str, value: Option<&JsString>) -> Self {
        self.opt(key, value.map(|s| Value::String(s.clone())))
    }

    pub(crate) fn object(self) -> Object {
        self.0
    }

    pub(crate) fn build(self) -> Value {
        Value::Object(self.0)
    }
}
