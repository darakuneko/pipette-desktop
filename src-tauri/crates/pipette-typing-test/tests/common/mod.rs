// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading the recorded fixtures.

// Each test binary uses its own part of these.
#![allow(dead_code)]

use std::collections::VecDeque;

use pipette_js_json::{JsString, Value};
use pipette_typing_test::entropy::Entropy;
use pipette_typing_test::run_state::Now;

/// The JSON of a gzip fixture written by Node (a header without fields).
pub fn fixture(bytes: &[u8]) -> Value {
    assert_eq!(&bytes[..4], &[0x1f, 0x8b, 8, 0], "a plain gzip header");
    let data = miniz_oxide::inflate::decompress_to_vec(&bytes[10..bytes.len() - 8]).expect("deflate data");
    pipette_js_json::parse(std::str::from_utf8(&data).expect("utf-8")).expect("json")
}

/// The recordings had one clock for both.
pub fn at(ms: f64) -> Now {
    Now { monotonic_ms: ms, wall_ms: ms }
}

pub const NULL: Value = Value::Null;

pub fn get<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.as_object().and_then(|o| o.get(key)).unwrap_or(&NULL)
}

pub fn array(value: &Value) -> &[Value] {
    match value {
        Value::Array(items) => items,
        _ => &[],
    }
}

pub fn number(value: &Value) -> f64 {
    match value {
        Value::Number(n) => *n,
        other => match get(other, "$n").as_str() {
            Some("NaN") => f64::NAN,
            Some("Infinity") => f64::INFINITY,
            Some("-Infinity") => f64::NEG_INFINITY,
            _ => panic!("not a number: {other:?}"),
        },
    }
}

pub fn opt_number(value: &Value) -> Option<f64> {
    (*value != Value::Null).then(|| number(value))
}

pub fn boolean(value: &Value) -> bool {
    *value == Value::Bool(true)
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("not a text: {value:?}"))
}

pub fn js(value: &Value) -> JsString {
    match value {
        Value::String(s) => s.clone(),
        other => panic!("not a string: {other:?}"),
    }
}

pub fn opt_js(value: &Value) -> Option<JsString> {
    (*value != Value::Null).then(|| js(value))
}

pub fn strings(value: &Value) -> Vec<JsString> {
    array(value).iter().map(js).collect()
}

/// The draws and ids of one recorded event.
#[derive(Debug, Default)]
pub struct Replay {
    pub random: VecDeque<f64>,
    pub ids: VecDeque<String>,
    pub context: String,
}

impl Replay {
    pub fn load(&mut self, random: &Value, ids: &Value) {
        self.random = array(random).iter().map(number).collect();
        self.ids = array(ids).iter().map(|v| text(v).to_owned()).collect();
    }

    pub fn assert_used(&self) {
        assert!(self.random.is_empty(), "{}: {} draws unused", self.context, self.random.len());
        assert!(self.ids.is_empty(), "{}: a run id unused", self.context);
    }
}

impl Entropy for Replay {
    fn random(&mut self) -> f64 {
        self.random.pop_front().unwrap_or_else(|| panic!("{}: a draw too many", self.context))
    }

    fn run_id(&mut self) -> String {
        self.ids.pop_front().unwrap_or_else(|| panic!("{}: a run id too many", self.context))
    }
}
