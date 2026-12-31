// SPDX-License-Identifier: GPL-2.0-or-later
//! Replays every call recorded while the TypeScript tests of the Typing Test
//! ran (scripts/port-goldens/pipette-typing-test.ts) and compares the
//! answers.

#[path = "../common/mod.rs"]
mod common;
mod input;
mod instances;
mod stats;
mod timeline;

use common::*;
use pipette_js_json::{Object, Value};
use pipette_keycodes::KeycodeTable;
use pipette_stats::LocalZone;

/// What a dispatcher gets besides the arguments.
pub struct Call<'a> {
    pub args: &'a [Value],
    pub result: &'a Value,
    pub now: f64,
    pub entropy: Replay,
    pub table: &'a KeycodeTable,
    pub zone: LocalZone,
}

impl Call<'_> {
    pub fn arg(&self, i: usize) -> &Value {
        self.args.get(i).unwrap_or(&NULL)
    }
}

pub fn obj<const N: usize>(entries: [(&str, Value); N]) -> Value {
    Value::Object(entries.into_iter().filter(|(_, v)| *v != Value::Null).collect::<Object>())
}

pub fn num(n: impl Into<f64>) -> Value {
    Value::Number(n.into())
}

pub fn size(n: usize) -> Value {
    Value::Number(n as f64)
}

pub fn opt<T: Into<Value>>(value: Option<T>) -> Value {
    value.map_or(Value::Null, Into::into)
}

pub fn opt_num(value: Option<f64>) -> Value {
    value.map_or(Value::Null, Value::Number)
}

pub fn list<T>(items: impl IntoIterator<Item = T>, f: impl Fn(T) -> Value) -> Value {
    Value::Array(items.into_iter().map(f).collect())
}

/// A `Map` as the recorder writes it.
pub fn map(entries: impl IntoIterator<Item = (Value, Value)>) -> Value {
    obj([("$map", list(entries, |(k, v)| Value::Array(vec![k, v])))])
}

pub fn map_entries(value: &Value) -> impl Iterator<Item = (&Value, &Value)> {
    array(get(value, "$map")).iter().map(|e| (&array(e)[0], &array(e)[1]))
}

/// The recorded calls answered differently on purpose: the call, the answer
/// here, and why.
const DIFFERENCES: [(&str, usize, &str, &str); 1] = [(
    "extractTokenIntervals",
    19,
    r#"{"$map":[["a",[200]]]}"#,
    "the last word of a run may lack the press that ended the run, which the matrix poll often sees \
     only after the run is over, so its other intervals count",
)];

/// The value without the properties that are null, and with the recorder's
/// non-finite numbers as numbers: a missing property and an undefined one
/// are the same.
fn normalize(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(normalize).collect()),
        Value::Object(object) if object.contains_key("$n") => match number(value) {
            n if n.is_nan() => Value::from("NaN"),
            n => Value::Number(n),
        },
        Value::Object(object) => Value::Object(
            object
                .iter()
                .filter(|(_, v)| **v != Value::Null)
                .map(|(k, v)| (k.clone(), normalize(v)))
                .collect(),
        ),
        Value::Number(n) if n.is_nan() => Value::from("NaN"),
        other => other.clone(),
    }
}

fn dispatch(name: &str, call: &mut Call<'_>) -> Option<Value> {
    input::dispatch(name, call)
        .or_else(|| stats::dispatch(name, call))
        .or_else(|| timeline::dispatch(name, call))
}

#[test]
fn recorded_calls_match() {
    let data = fixture(include_bytes!("../fixtures/calls.json.gz"));
    let zone = LocalZone::named(text(get(&data, "tz"))).expect("zone");
    let mut failures = Vec::new();
    let mut unhandled = Vec::new();
    let (mut checked, mut skipped) = (0, 0);
    let calls = get(&data, "calls").as_object().expect("calls");
    let tables = [KeycodeTable::new(5), KeycodeTable::new(6)];
    for (name, recorded) in calls.iter() {
        let name = name.to_string_lossy();
        for (index, record) in array(recorded).iter().enumerate() {
            let mut call = Call {
                args: array(get(record, "args")),
                result: get(record, "result"),
                now: number(get(record, "now")),
                entropy: Replay { context: format!("{name} #{index}"), ..Replay::default() },
                table: &tables[usize::from(number(get(record, "protocol")) >= 6.0)],
                zone: zone.clone(),
            };
            call.entropy.random = array(get(record, "random")).iter().map(number).collect();
            call.entropy.ids.push_back("new-run-id".to_owned());
            let Some(actual) = dispatch(&name, &mut call) else {
                unhandled.push(name.to_string());
                break;
            };
            if actual == Value::from(SKIP) {
                skipped += 1;
                continue;
            }
            assert!(call.entropy.random.is_empty(), "{name} #{index}: draws unused");
            checked += 1;
            let stated = DIFFERENCES.iter().find(|&&(n, i, ..)| n == name && i == index);
            let (want, got) = match stated {
                Some(&(_, _, here, why)) => {
                    let here = pipette_js_json::parse(here).expect("stated answer");
                    assert!(normalize(call.result) != normalize(&here), "{name} #{index} agrees: {why}");
                    (normalize(&here), normalize(&actual))
                }
                None => (normalize(call.result), normalize(&actual)),
            };
            if want != got {
                failures.push(format!(
                    "{name} #{index}\n  args {}\n  want {}\n  got  {}",
                    pipette_js_json::stringify(get(record, "args")),
                    pipette_js_json::stringify(&want),
                    pipette_js_json::stringify(&got),
                ));
            }
        }
    }
    let (instance_calls, instance_failures) = instances::replay(get(&data, "instances"));
    failures.extend(instance_failures);
    println!("{checked} calls ({skipped} skipped), {instance_calls} method calls on instances");
    let shown: Vec<String> = failures.iter().take(12).map(|f| f.chars().take(1500).collect()).collect();
    assert!(
        failures.is_empty() && unhandled.is_empty(),
        "unhandled: {unhandled:?}\n{} failures:\n{}",
        failures.len(),
        shown.join("\n")
    );
}

/// A recorded call that cannot be replayed.
pub const SKIP: &str = "\u{0}skip";
