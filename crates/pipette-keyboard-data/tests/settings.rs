// SPDX-License-Identifier: GPL-2.0-or-later
// What the crate reads and writes of a keyboard's settings file, against what
// the TypeScript does with the same file and patch.
//
// Where this build differs on purpose: a patch may give back an invalid value
// that the file holds, at the place it holds it. The TypeScript refuses such a
// patch; here the file keeps what it has.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_js_json::{Object, Value};
use pipette_keyboard_data::pipette_settings::*;
use pipette_keyboard_data::{DevicePrefsDefaults, InvalidSettings, patch_settings_text, validate_ipc_prefs};

struct Fixture {
    value: Value,
    now: i64,
}

impl Fixture {
    fn load() -> Self {
        let value = fixture("settings.json");
        let now = number(at(&value, "now")) as i64;
        Self { value, now }
    }

    /// The text of a stored file, `None` for one that is not there.
    fn file(&self, place: &Value) -> Option<String> {
        match &list(at(&self.value, "files"))[number(place) as usize] {
            Value::Null => None,
            file => Some(text(file)),
        }
    }

    fn new_file(&self) -> PipetteSettings {
        let config = at(&self.value, "config");
        new_settings_base(has(config, "defaultKeyboardLayout"), has(config, "defaultAutoAdvance"))
    }

    fn patched(&self, content: Option<&str>, patch: &Object) -> Result<String, InvalidSettings> {
        patch_settings_text(content, || self.new_file(), |_| patch.clone(), self.now)
    }
}

fn parse(text: &str) -> Value {
    pipette_js_json::parse(text).unwrap()
}

#[test]
fn reads_as_the_typescript_does() {
    let fixture = Fixture::load();
    let d = list(at(&fixture.value, "defaults"));
    let defaults = DevicePrefsDefaults {
        keyboard_layout: text(&d[0]).into(),
        auto_advance: flag(&d[1]),
        layer_panel_open: flag(&d[2]),
        basic_view_type: text(&d[3]),
        split_key_mode: text(&d[4]),
        quick_select: flag(&d[5]),
    };
    let fields: Vec<String> = list(at(&fixture.value, "fields")).iter().map(text).collect();
    let config = at(&fixture.value, "config");
    let filled = [
        ("_rev", Value::Number(1.0)),
        ("keyboardLayout", at(config, "defaultKeyboardLayout").clone()),
        ("autoAdvance", at(config, "defaultAutoAdvance").clone()),
        ("layerNames", Value::Array(Vec::new())),
    ];
    let mut reads = 0;
    for case in list(at(&fixture.value, "reads")) {
        let input = fixture.file(at(case, "file")).unwrap();
        let expected = parse(&text(at(case, "read")));
        let expected = expected.as_object().unwrap();
        let readable = parse_pipette_settings(&input).unwrap().readable();
        let mut ours = readable.as_object().unwrap().clone();
        // The TypeScript gives the version it writes, whatever the file says,
        // and fills in what every reader needs.
        ours.insert("_rev", Value::Number(1.0));
        for (key, value) in &filled {
            if !ours.contains_key(key) {
                ours.insert(*key, value.clone());
            }
        }
        for field in &fields {
            assert_eq!(ours.get(field).map(json), expected.get(field).map(json), "{field}: {input}");
        }
        let prefs = validate_ipc_prefs(Some(&parse(&input)), &defaults).unwrap();
        assert_same(&prefs.to_value(), at(case, "prefs"), &input);
        reads += 1;
    }
    assert!(reads > 900, "{reads} reads");
    for content in list(at(&fixture.value, "notObjects")) {
        assert!(parse_pipette_settings(&text(content)).is_none(), "{content:?}");
    }
}

#[test]
fn writes_as_the_typescript_does() {
    let fixture = Fixture::load();
    let (mut written, mut refused, mut given_back) = (0, 0, Vec::new());
    for case in list(at(&fixture.value, "writes")) {
        let content = fixture.file(at(case, "file"));
        let patch = at(case, "patch").as_object().unwrap();
        let context = format!("{} over {content:?}", json(at(case, "patch")));
        let result = fixture.patched(content.as_deref(), patch);
        let expected = text(at(case, "result"));
        if flag(at(case, "valid")) {
            assert_text(&result.unwrap_or_else(|e| panic!("{e}: {context}")), &expected, &context);
            written += 1;
            continue;
        }
        // Only what the file already holds gets through, and it is written as
        // the TypeScript merges it.
        match result {
            Err(InvalidSettings) => refused += 1,
            Ok(result) => {
                assert_text(&result, &expected, &context);
                given_back.push(context);
            }
        }
    }
    println!("accepted though the TypeScript refuses the patch: {given_back:#?}");
    assert!(written > 2000 && refused > 100, "{written} written, {refused} refused");
}

/// Writers such as a rename build a value from the stored one, invalid parts
/// included.
#[test]
fn giving_back_what_is_stored_changes_nothing() {
    let fixture = Fixture::load();
    for case in list(at(&fixture.value, "reads")) {
        let content = fixture.file(at(case, "file")).unwrap();
        let stored = parse(&content);
        // A null removes a field, and the version stays the file's.
        let patch: Object = stored
            .as_object()
            .unwrap()
            .iter()
            .filter(|(key, value)| **value != Value::Null && **key != *"_rev")
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let unchanged = fixture.patched(Some(&content), &Object::new()).unwrap();
        let written = fixture.patched(Some(&content), &patch).unwrap_or_else(|e| panic!("{e}: {content}"));
        assert_text(&written, &unchanged, &content);
    }
}

#[test]
fn a_new_file_starts_as_the_typescript_starts_it() {
    let fixture = Fixture::load();
    for case in list(at(&fixture.value, "newBases")) {
        let config = at(case, "config");
        let base = new_settings_base(has(config, "defaultKeyboardLayout"), has(config, "defaultAutoAdvance"));
        assert_text(&base.to_json(), &text(at(case, "result")), &json(config));
    }
}

#[test]
fn a_merge_in_memory_keeps_an_invalid_value_over_its_default() {
    let fixture = Fixture::load();
    let filters = json(at(at(&fixture.value, "analyzeDefaults"), "filters"));
    let stored = r#"{"analyze":{"filters":{"activity":{"calendar":{"endMonthIso":"next"}}}}}"#;
    let base = parse_pipette_settings(stored).unwrap();
    // The merge takes the current month of the system time zone, which is that
    // of UTC or of a day beside it.
    let now = pipette_time::now_ms();
    let kept = [-86_400_000, 0, 86_400_000].into_iter().any(|offset| {
        let month = pipette_time::iso_8601_millis(now + offset);
        let filters = filters.replace("2026-07", &month[..7]);
        let patch = parse(&format!(r#"{{"analyze":{{"filters":{filters}}}}}"#));
        merge_defined(&base, patch.as_object().unwrap()).to_json().contains(r#""endMonthIso":"next""#)
    });
    assert!(kept);
}
