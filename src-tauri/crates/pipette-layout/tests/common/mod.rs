// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading the recorded fixtures and comparing results with them, numbers bit
//! for bit.

#![allow(dead_code)]

use std::collections::HashMap;

use pipette_js_json::{Object, Value};
use pipette_layout::{EncoderPos, KeyPosition, KleKey, MatrixPos};

/// Parsed with `JSON.parse`'s number rounding, so the recorded bits come back.
pub fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    pipette_js_json::parse(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

pub fn get<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.as_object().and_then(|object| object.get(key)).unwrap_or_else(|| panic!("no member {key}"))
}

pub fn list(value: &Value) -> &[Value] {
    match value {
        Value::Array(items) => items,
        other => panic!("not an array: {other:?}"),
    }
}

/// A recorded number, NaN, the infinities and -0 being strings.
pub fn num(value: &Value) -> f64 {
    match value {
        Value::Number(n) => *n,
        Value::String(s) => match s.as_str() {
            Some("NaN") => f64::NAN,
            Some("Infinity") => f64::INFINITY,
            Some("-Infinity") => f64::NEG_INFINITY,
            Some("-0") => -0.0,
            other => panic!("not a number: {other:?}"),
        },
        other => panic!("not a number: {other:?}"),
    }
}

pub fn text(value: &Value) -> String {
    value.as_str().unwrap_or_else(|| panic!("not a string: {value:?}")).to_owned()
}

fn show(value: &Value) -> String {
    pipette_js_json::stringify(value)
}

/// How far a value that went through a sine or cosine may be from the recorded
/// one. They differ in the last bit between math libraries (and between the
/// browsers the TypeScript runs in); every other number is compared bit for
/// bit.
pub const ROTATION_TOLERANCE: f64 = 1e-9;

/// Asserts that `actual` is the recorded `expected`.
#[track_caller]
pub fn check(expected: &Value, actual: &Value, context: &str) {
    check_within(expected, actual, 0.0, context);
}

/// [`check`] for rotated geometry: numbers within [`ROTATION_TOLERANCE`].
#[track_caller]
pub fn check_rotated(expected: &Value, actual: &Value, context: &str) {
    check_within(expected, actual, ROTATION_TOLERANCE, context);
}

/// [`check_rotated`] when any of `keys` is rotated, else [`check`].
#[track_caller]
pub fn check_geometry(expected: &Value, actual: &Value, keys: &[KleKey], context: &str) {
    if keys.iter().any(|key| key.rotation != 0.0) {
        check_rotated(expected, actual, context);
    } else {
        check(expected, actual, context);
    }
}

#[track_caller]
fn check_within(expected: &Value, actual: &Value, tolerance: f64, context: &str) {
    if let Err(path) = compare(expected, actual, tolerance) {
        panic!("{context}{path}\nexpected {}\n  actual {}", show(expected), show(actual));
    }
}

fn compare(expected: &Value, actual: &Value, tolerance: f64) -> Result<(), String> {
    match (expected, actual) {
        (_, Value::Number(a)) => {
            let e = num(expected);
            let near = tolerance > 0.0 && (e - a).abs() <= tolerance;
            if near || e.to_bits() == a.to_bits() || (e.is_nan() && a.is_nan()) {
                Ok(())
            } else {
                Err(format!(": {e:?} != {a:?}"))
            }
        }
        (Value::Array(e), Value::Array(a)) => {
            if e.len() != a.len() {
                return Err(format!(": length {} != {}", e.len(), a.len()));
            }
            for (i, (e, a)) in e.iter().zip(a).enumerate() {
                compare(e, a, tolerance).map_err(|path| format!("[{i}]{path}"))?;
            }
            Ok(())
        }
        (Value::Object(e), Value::Object(a)) => {
            if e.len() != a.len() {
                return Err(format!(": {} members != {}", e.len(), a.len()));
            }
            for (key, e) in e.iter() {
                let key = key.to_string_lossy();
                let a = a.get(&key).ok_or_else(|| format!(".{key}: missing"))?;
                compare(e, a, tolerance).map_err(|path| format!(".{key}{path}"))?;
            }
            Ok(())
        }
        (e, a) if e == a => Ok(()),
        _ => Err(": differs".to_owned()),
    }
}

pub fn n(value: f64) -> Value {
    Value::Number(value)
}

pub fn s(value: &str) -> Value {
    Value::from(value)
}

pub fn numbers<const N: usize>(values: [f64; N]) -> Value {
    Value::Array(values.into_iter().map(n).collect())
}

pub fn array<T>(items: impl IntoIterator<Item = T>, f: impl FnMut(T) -> Value) -> Value {
    Value::Array(items.into_iter().map(f).collect())
}

pub fn object<const N: usize>(members: [(&str, Value); N]) -> Value {
    Value::Object(members.into_iter().collect::<Object>())
}

pub fn optional<T>(value: Option<T>, f: impl FnOnce(T) -> Value) -> Value {
    value.map_or(Value::Null, f)
}

fn slots<T>(value: &Value, f: impl Fn(&Value) -> T) -> [Option<T>; 12] {
    let items = list(value);
    std::array::from_fn(|i| items.get(i).filter(|v| **v != Value::Null).map(&f))
}

/// The position the recorded row, column and encoder numbers stand for: what a
/// lookup with them finds, none where it finds nothing or where an encoder's
/// label is unusable.
fn position(value: &Value) -> KeyPosition {
    let f = |name| num(get(value, name));
    let index = |x: f64| (x >= 0.0 && x <= f64::from(u32::MAX)).then_some(x as u32);
    let (idx, dir) = (f("encoderIdx"), f("encoderDir"));
    if idx >= 0.0 {
        let direction = (dir == 0.0 || dir == 1.0).then_some(dir as u8);
        return KeyPosition::Encoder(index(idx).zip(direction).map(|(i, d)| EncoderPos::new(i, d)));
    }
    let marked = list(get(value, "labels")).get(4).and_then(Value::as_str) == Some("e");
    let switch = index(f("row")).zip(index(f("col"))).map(|(r, c)| MatrixPos::new(r, c));
    KeyPosition::Switch(switch.filter(|_| !marked))
}

/// A recorded `KleKey`.
pub fn key(value: &Value) -> KleKey {
    let f = |name| num(get(value, name));
    let flag = |name| get(value, name).is_truthy();
    KleKey {
        x: f("x"),
        y: f("y"),
        width: f("width"),
        height: f("height"),
        x2: f("x2"),
        y2: f("y2"),
        width2: f("width2"),
        height2: f("height2"),
        rotation: f("rotation"),
        rotation_x: f("rotationX"),
        rotation_y: f("rotationY"),
        color: text(get(value, "color")),
        labels: slots(get(value, "labels"), text),
        text_color: slots(get(value, "textColor"), text),
        text_size: slots(get(value, "textSize"), num),
        position: position(value),
        layout_index: f("layoutIndex"),
        layout_option: f("layoutOption"),
        decal: flag("decal"),
        nub: flag("nub"),
        stepped: flag("stepped"),
        ghost: flag("ghost"),
    }
}

pub fn keys(value: &Value) -> Vec<KleKey> {
    list(value).iter().map(key).collect()
}

pub fn key_value(key: &KleKey) -> Value {
    let strings = |items: &[Option<String>]| array(items, |v| optional(v.as_deref(), s));
    object([
        ("x", n(key.x)),
        ("y", n(key.y)),
        ("width", n(key.width)),
        ("height", n(key.height)),
        ("x2", n(key.x2)),
        ("y2", n(key.y2)),
        ("width2", n(key.width2)),
        ("height2", n(key.height2)),
        ("rotation", n(key.rotation)),
        ("rotationX", n(key.rotation_x)),
        ("rotationY", n(key.rotation_y)),
        ("color", s(&key.color)),
        ("labels", strings(&key.labels)),
        ("textColor", strings(&key.text_color)),
        ("textSize", array(key.text_size, |v| optional(v, n))),
        ("position", s(&format!("{:?}", key.position))),
        ("layoutIndex", n(key.layout_index)),
        ("layoutOption", n(key.layout_option)),
        ("decal", Value::Bool(key.decal)),
        ("nub", Value::Bool(key.nub)),
        ("stepped", Value::Bool(key.stepped)),
        ("ghost", Value::Bool(key.ghost)),
    ])
}

pub fn keys_value(keys: &[KleKey]) -> Value {
    array(keys, key_value)
}

/// A recorded key with its flags as booleans: the TypeScript keeps whatever
/// value the KLE data gave them.
pub fn normalized(recorded: &Value) -> Value {
    key_value(&key(recorded))
}

pub fn options(value: &Value) -> pipette_layout::LayoutOptionValues {
    list(value).iter().map(|pair| (num(&list(pair)[0]) as u32, num(&list(pair)[1]) as u32)).collect()
}

/// A recorded "row,col" position.
pub fn matrix_pos(value: &Value) -> MatrixPos {
    let text = text(value);
    let (row, col) = text.split_once(',').expect("row,col");
    MatrixPos::new(row.parse().expect("row"), col.parse().expect("col"))
}

pub fn cells(value: &Value) -> HashMap<MatrixPos, MatrixPos> {
    list(value)
        .iter()
        .map(|cell| {
            let cell = list(cell);
            let effective = MatrixPos::new(num(&cell[1]) as u32, num(&cell[2]) as u32);
            (matrix_pos(&cell[0]), effective)
        })
        .collect()
}
