// SPDX-License-Identifier: GPL-2.0-or-later
//! A settings file written in place of one that held no JSON object carries
//! the names of the fields changed since in [`MARKER`], an `analyze` field as
//! `analyze.<name>`, and no `_updatedAt`: everything else in it is a default,
//! so it must not outrank Drive's copy until the two have been merged. Drive's
//! settings are then the base, with the named fields on top; a list or a map
//! is added to Drive's (src/shared/pipette-settings-lists.ts has the same
//! rules).

use std::collections::HashSet;

use pipette_js_json::{Object, Value};
use pipette_time::iso_8601_millis;

/// The field names of a file not merged yet.
pub(super) const MARKER: &str = "_afterDamage";

/// The results a keyboard keeps (src/renderer/typing-test/types.ts).
const MAX_TYPING_TEST_RESULTS: usize = 500;

/// The goal shown without a saved one (src/shared/types/pipette-settings.ts).
const DEFAULT_GOAL_DAYS: f64 = 10.0;
const DEFAULT_GOAL_KEYSTROKES: f64 = 1000.0;

/// Whether `name` holds a list or a map that is added to. One the file lacks
/// was not seen, so it stays; any other field the file lacks was removed.
fn is_added_to(name: &str) -> bool {
    matches!(
        name,
        "typingTestResults"
            | "layerNames"
            | "typingTestComparisonBaselines"
            | "viewMatrix"
            | "analyze.fingerAssignments"
            | "analyze.goalHistory"
    )
}

fn date(result: &Value) -> Option<&str> {
    result.as_object()?.get("date")?.as_str()
}

/// The stored results and the changed ones it lacks, newest first.
fn added_results(stored: &[Value], changed: &[Value]) -> Vec<Value> {
    let held: HashSet<&str> = stored.iter().filter_map(date).collect();
    let new = changed.iter().filter(|r| date(r).is_none_or(|d| !held.contains(d)));
    let mut all: Vec<Value> = new.chain(stored).cloned().collect();
    all.sort_by(|a, b| date(b).cmp(&date(a)));
    all.truncate(MAX_TYPING_TEST_RESULTS);
    all
}

/// A name replaces the stored one of its layer; a layer without one keeps it.
fn added_layer_names(stored: &[Value], changed: &[Value]) -> Vec<Value> {
    let named =
        |name: &&Value| !matches!(name, Value::Null) && !matches!(name, Value::String(s) if s.is_empty());
    (0..stored.len().max(changed.len()))
        .map(|i| changed.get(i).filter(named).or_else(|| stored.get(i)).cloned().unwrap_or_else(|| "".into()))
        .collect()
}

/// `changed`, the value of the field `name` made without knowing `stored`, as
/// it is put on it: added to a list or a map, in place of any other value.
/// `None` when neither has one.
pub fn add_to_stored(name: &str, stored: Option<&Value>, changed: Option<&Value>) -> Option<Value> {
    let Some(changed) = changed else { return stored.cloned() };
    Some(match (name, stored, changed) {
        ("typingTestResults", Some(Value::Array(stored)), Value::Array(changed)) => {
            Value::Array(added_results(stored, changed))
        }
        ("layerNames", Some(Value::Array(stored)), Value::Array(changed)) => {
            Value::Array(added_layer_names(stored, changed))
        }
        (
            "typingTestComparisonBaselines" | "viewMatrix" | "analyze.fingerAssignments",
            Some(Value::Object(stored)),
            Value::Object(changed),
        ) => {
            let mut all = stored.clone();
            for (key, value) in changed.iter() {
                all.insert(key.clone(), value.clone());
            }
            Value::Object(all)
        }
        _ => changed.clone(),
    })
}

/// The stored goal history followed by the entries made after the damage. The
/// first of those retired the goal shown, which was the default, so it retires
/// the stored goal instead.
fn goal_history(stored: &Object, changed: &Value) -> Value {
    let mut history = match stored.get("goalHistory") {
        Some(Value::Array(entries)) => entries.clone(),
        _ => Vec::new(),
    };
    let mut added = match changed {
        Value::Array(entries) => entries.clone(),
        _ => Vec::new(),
    };
    if let Some(Value::Object(first)) = added.first_mut() {
        for (entry, goal, default) in [
            ("days", "goalDays", DEFAULT_GOAL_DAYS),
            ("keystrokes", "goalKeystrokes", DEFAULT_GOAL_KEYSTROKES),
        ] {
            let was = stored.get(goal).filter(|v| matches!(v, Value::Number(_)));
            first.insert(entry, was.cloned().unwrap_or(Value::Number(default)));
        }
    }
    history.extend(added);
    Value::Array(history)
}

fn analyze_of(settings: &Object) -> Object {
    match settings.get("analyze") {
        Some(Value::Object(analyze)) => analyze.clone(),
        _ => Object::new(),
    }
}

/// Puts the field `name` of `changed`, stored as `key`, on `target`.
fn put(target: &mut Object, key: &str, name: &str, changed: &Object) {
    match add_to_stored(name, target.get(key), changed.get(key)) {
        Some(value) if changed.get(key).is_some() || is_added_to(name) => {
            target.insert(key, value);
        }
        _ => {
            target.remove(key);
        }
    }
}

/// `file` as the stored settings from `now_ms` on: without the marker, and
/// with that time.
pub(super) fn settled(mut file: Object, now_ms: i64) -> Object {
    file.remove(MARKER);
    file.remove("_updatedAt");
    file.insert("_updatedAt", iso_8601_millis(now_ms).into());
    file
}

/// `base` with the fields `named` by the marker of `local` put on it.
pub(super) fn merged(base: Object, local: &Object, named: &[Value], now_ms: i64) -> Object {
    let base_analyze = analyze_of(&base);
    let local_analyze = analyze_of(local);
    let mut merged = base;
    let mut analyze = base_analyze.clone();
    let mut analyze_named = false;
    for name in named.iter().filter_map(Value::as_str) {
        match name.strip_prefix("analyze.") {
            Some("goalHistory") => {
                analyze_named = true;
                if let Some(changed) = local_analyze.get("goalHistory") {
                    analyze.insert("goalHistory", goal_history(&base_analyze, changed));
                }
            }
            Some(key) => {
                analyze_named = true;
                put(&mut analyze, key, name, &local_analyze);
            }
            None => put(&mut merged, name, name, local),
        }
    }
    if analyze_named {
        merged.insert("analyze", Value::Object(analyze));
    }
    settled(merged, now_ms)
}
