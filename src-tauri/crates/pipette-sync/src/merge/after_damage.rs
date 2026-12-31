// SPDX-License-Identifier: GPL-2.0-or-later
//! A settings file written in place of one that held no JSON object carries
//! the names of the fields changed since, an `analyze` field as
//! `analyze.<name>`, and the time of the last change in [`MARKER`], and no
//! `_updatedAt`: everything else in it is a default, so it must not outrank
//! another copy until the two have been merged. That copy is then the base,
//! with the named fields on top; a list or a map is added to the base's
//! (src/shared/pipette-settings-lists.ts has the same rules), and a single
//! value of a base changed after the last change here stays. A named field is
//! taken whole, so the defaults a filter object or the untouched half of the
//! goal holds go with it.
//!
//! An export imported over such a file is put under it in the same way. The
//! file stays unmerged, with the time of the export as `base` in the marker,
//! and the merge takes the newer of the export and Drive's copy as the base.
//!
//! The marker counts only without `_updatedAt`: a version that does not know
//! it writes a time and keeps it. It never leaves this computer.

use std::collections::HashSet;

use pipette_js_json::{Object, Value};
use pipette_time::{date_value_ms, iso_8601_millis};

/// The fields and the time of a file not merged yet.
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

/// The time of `value` in ms, 0 for a missing, falsy or invalid one.
pub(crate) fn time_of(value: Option<&Value>) -> f64 {
    value.filter(|v| v.is_truthy()).and_then(date_value_ms).unwrap_or(0.0)
}

/// The named fields and the time of the last change of `settings`, when they
/// are those of a file not merged yet.
pub(crate) fn unmerged(settings: &Object) -> Option<(Vec<Value>, f64)> {
    if settings.contains_key("_updatedAt") {
        return None;
    }
    let Some(Value::Object(marker)) = settings.get(MARKER) else { return None };
    let Some(Value::Array(fields)) = marker.get("fields") else { return None };
    Some((fields.clone(), time_of(marker.get("at"))))
}

/// The time of the export imported over a file not merged yet, else 0.
pub(crate) fn imported_at(settings: &Object) -> f64 {
    match settings.get(MARKER) {
        Some(Value::Object(marker)) => time_of(marker.get("base")),
        _ => 0.0,
    }
}

/// `file` as the stored settings from `ms` on: without the marker, and with
/// that time.
pub(super) fn settled(mut file: Object, ms: i64) -> Object {
    file.remove(MARKER);
    file.remove("_updatedAt");
    file.insert("_updatedAt", iso_8601_millis(ms).into());
    file
}

/// `settings` as they go into a bundle or come out of one: without the marker,
/// a file not merged yet with the time of its last change.
pub(crate) fn for_others(mut settings: Object, now_ms: i64) -> Object {
    match unmerged(&settings) {
        Some((_, at)) => {
            let at = at.max(imported_at(&settings));
            settled(settings, if at > 0.0 { at as i64 } else { now_ms })
        }
        None => {
            settings.remove(MARKER);
            settings
        }
    }
}

/// `base` with the fields `named` of `local`, last changed at `at`, put on it.
/// The result is newer than `base`, whatever this clock says.
pub(super) fn merged(base: Object, local: &Object, named: &[Value], at: f64, now_ms: i64) -> Object {
    let base_time = time_of(base.get("_updatedAt"));
    settled(put_on(base, local, named, at), now_ms.max(base_time as i64 + 1))
}

/// The export `base` with the fields `named` of `local` put on it, not merged
/// with Drive's copy yet.
pub(crate) fn imported(base: Object, local: &Object, named: &[Value], at: f64) -> Object {
    let time = base.get("_updatedAt").cloned();
    let mut marker = match local.get(MARKER) {
        Some(Value::Object(marker)) => marker.clone(),
        _ => Object::new(),
    };
    marker.remove("base");
    if let Some(time) = time {
        marker.insert("base", time);
    }
    let mut file = put_on(base, local, named, at);
    file.remove("_updatedAt");
    file.insert(MARKER, Value::Object(marker));
    file
}

fn put_on(base: Object, local: &Object, named: &[Value], at: f64) -> Object {
    let base_time = time_of(base.get("_updatedAt"));
    // Changed elsewhere after the last change here.
    let base_is_newer = base_time > at;
    let base_analyze = analyze_of(&base);
    let local_analyze = analyze_of(local);
    let mut merged = base;
    let mut analyze = base_analyze.clone();
    let mut analyze_named = false;
    for name in named.iter().filter_map(Value::as_str) {
        // The goal history goes with the goal, a single value.
        if base_is_newer && (!is_added_to(name) || name == "analyze.goalHistory") {
            continue;
        }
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
    merged
}
