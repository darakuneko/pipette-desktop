// SPDX-License-Identifier: GPL-2.0-or-later
// The rules that read no connected keyboard: checks of a file, favorites,
// settings files, CSV and names.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_js_json::Value;
use pipette_keyboard_data::csv_export::build_csv;
use pipette_keyboard_data::favorite_data::*;
use pipette_keyboard_data::favorite_transfer::*;
use pipette_keyboard_data::favorite_types::FavoriteType;
use pipette_keyboard_data::keymap_export::{KeymapExportInput, generate_keymap_c};
use pipette_keyboard_data::pipette_settings::*;
use pipette_keyboard_data::qmk_settings::*;
use pipette_keyboard_data::snapshot_filename::*;
use pipette_keyboard_data::vil_compat::*;
use pipette_keyboard_data::vil_file::*;
use pipette_keyboard_data::{
    DevicePrefsDefaults, InvalidSettings, VilFile, patch_settings_text, validate_ipc_prefs,
};

fn parse(text: &str) -> Value {
    pipette_js_json::parse(text).unwrap()
}

#[test]
fn checks_of_a_file() {
    let fixture = fixture("pure.json");
    let cases = at(&fixture, "vil");
    for case in list(at(cases, "files")) {
        let input = text(at(case, "text"));
        let parsed = pipette_js_json::parse(&input).ok();
        let ok = parsed.as_ref().is_some_and(is_vil_file);
        assert_eq!(ok, flag(at(case, "isVilFile")), "{input}");
        let file = VilFile::parse(&input);
        assert_eq!(file.is_ok(), ok, "{input}");
        let Ok(file) = file else { continue };
        assert_eq!(file.is_v1(), flag(at(case, "v1")), "{input}");
        match has(at(case, "validKeycodes"), "ok") {
            Some(expected) => assert_eq!(file.has_valid_keycodes(), flag(expected), "{input}"),
            // The TypeScript throws on an entry that is no object.
            None => assert!(!file.has_valid_keycodes(), "{input}"),
        }
    }
    for case in list(at(cases, "definitions")) {
        let input = text(at(case, "text"));
        let parsed = pipette_js_json::parse(&input).ok();
        let ok = parsed.as_ref().is_some_and(is_keyboard_definition);
        assert_eq!(ok, flag(at(case, "result")), "{input}");
    }
    for case in list(at(cases, "layers")) {
        let keymap = at(case, "keymap");
        assert_eq!(derive_layer_count(keymap), number(at(case, "count")), "{}", json(keymap));
    }
    for case in list(at(cases, "migrate")) {
        let vil = text(at(case, "vil"));
        let context = at(case, "context");
        let n = |key: &str| has(context, key).map(number);
        let migration = MigrationContext {
            definition: has(context, "definition").cloned(),
            via_protocol: n("viaProtocol"),
            vial_protocol: n("vialProtocol"),
            feature_flags: n("featureFlags"),
        };
        // Migration reads no other property, so the last case is not a whole
        // file.
        let file = VilFile::parse(&vil).unwrap_or_else(|_| {
            let mut file = VilFile::parse(EMPTY_FILE).unwrap();
            for key in [
                "keymap",
                "encoderLayout",
                "layoutOptions",
                "tapDance",
                "combo",
                "keyOverride",
                "altRepeatKey",
                "qmkSettings",
            ] {
                file = remove(&file, key);
            }
            for (key, value) in parse(&vil).as_object().unwrap().iter() {
                file.set(&key.to_string_lossy(), value.clone());
            }
            file
        });
        let migrated = file.migrate_to_v2(&migration).to_json_pretty();
        let expected = text(at(case, "result"));
        // The properties of the stand-in file come in another order.
        if VilFile::parse(&vil).is_ok() {
            assert_text(&migrated, &expected, &vil);
        }
    }
    for case in list(at(cases, "uids")) {
        let uid = text(at(case, "uid"));
        let result = uid_to_decimal(&uid).and_then(|d| Ok((uid_decimal_to_hex(&d)?, d)));
        match has(at(case, "result"), "ok") {
            None => assert!(result.is_err(), "{uid:?}"),
            Some(expected) => {
                let (hex, decimal) = result.unwrap_or_else(|e| panic!("{uid:?}: {e}"));
                assert_eq!(decimal, text(at(expected, "decimal")), "{uid:?}");
                assert_eq!(hex, text(at(expected, "hex")), "{uid:?}");
            }
        }
    }
    for case in list(at(cases, "extract")) {
        let raw = text(at(case, "raw"));
        assert_eq!(extract_uid_from_json(&raw), text(at(case, "result")), "{raw}");
    }
    for case in list(at(cases, "stringified")) {
        let obj = at(case, "obj").as_object().unwrap();
        let out = stringify_with_big_int_uid(obj, &text(at(case, "uid")));
        assert_text(&out, &text(at(case, "result")), "uid");
    }
}

const EMPTY_FILE: &str = r#"{"uid":"","keymap":{},"encoderLayout":{},"macros":[],"layoutOptions":0,"tapDance":[],"combo":[],"keyOverride":[],"altRepeatKey":[],"qmkSettings":{}}"#;

fn remove(file: &VilFile, key: &str) -> VilFile {
    let mut object = file.object().clone();
    object.remove(key);
    // Not a whole file any more: rebuilt below before it is used.
    let mut out = VilFile::parse(EMPTY_FILE).unwrap();
    for (k, v) in object.iter() {
        out.set(&k.to_string_lossy(), v.clone());
    }
    out
}

fn favorite_type(value: &Value) -> FavoriteType {
    FavoriteType::parse(&text(value)).unwrap()
}

fn export_value(file: &ExportFile) -> Value {
    object(vec![("defaultFilename", js_text(&file.default_filename)), ("content", js_text(&file.content))])
}

fn export_result(result: Result<ExportFile, FavoriteTransferError>) -> Value {
    match result {
        Ok(file) => export_value(&file),
        Err(error) => object(vec![("error", js_text(&error.to_string()))]),
    }
}

#[test]
fn favorite_exports() {
    let fixture = fixture("pure.json");
    let favorites = at(&fixture, "favorites");
    let now = number(at(favorites, "now")) as i64;
    for case in list(at(favorites, "exports")) {
        let scope = favorite_type(at(case, "scope"));
        let protocol = number(at(case, "vialProtocol"));
        let context = format!("{scope:?} at {protocol}");
        let bodies = list(at(case, "bodies"));
        let built = build_favorite_export(scope, protocol, bodies, false, now);
        assert_same(&export_result(built), at(case, "built"), &context);
        let singles = [&bodies[0], &bodies[bodies.len() - 1]];
        for (body, expected) in singles.into_iter().zip(list(at(case, "single"))) {
            let built = build_favorite_export(scope, protocol, std::slice::from_ref(body), true, now);
            assert_same(&export_result(built), expected, &context);
        }
        let bad = object(vec![("label", js_text("bad")), ("savedAt", js_text("s")), ("body", js_text("x"))]);
        let built = build_favorite_export(scope, protocol, &[bad], true, now);
        assert_same(&export_result(built), &list(at(case, "single"))[2], &context);
        let built = build_favorite_export(scope, protocol, &[], false, now);
        assert_same(&export_result(built), at(case, "empty"), &context);
        let body = &bodies[0];
        let hub = favorite_hub_export(
            scope,
            protocol,
            has(body, "label"),
            has(body, "savedAt"),
            &text(at(body, "body")),
            now,
        );
        assert_eq!(hub.unwrap(), text(at(at(case, "hub"), "json")), "{context}");
        for current in list(at(case, "current")) {
            let data = text(at(current, "dataJson"));
            let built = build_current_favorite_export(scope, protocol, &data, now);
            match has(at(current, "result"), "ok") {
                Some(expected) => assert_same(&export_result(built), expected, &format!("{context} {data}")),
                None => assert!(built.is_err(), "{context} {data}"),
            }
        }
    }
}

fn plan_value(plan: &ImportPlan) -> Value {
    let batches = plan.batches.iter().map(|batch| {
        let entries = batch.entries.iter().map(|e| {
            object(vec![
                ("label", Value::String(e.label.clone())),
                ("savedAt", Value::String(e.saved_at.clone())),
                ("body", Value::String(e.body.clone())),
            ])
        });
        object(vec![("type", js_text(batch.ty.name())), ("entries", Value::Array(entries.collect()))])
    });
    let mut value =
        vec![("batches", Value::Array(batches.collect())), ("skipped", Value::Number(plan.skipped as f64))];
    if let Some(failure) = &plan.failure {
        value.push(("failure", js_text(&failure.to_string())));
    }
    object(value)
}

#[test]
fn favorite_imports() {
    let fixture = fixture("pure.json");
    let favorites = at(&fixture, "favorites");
    for case in list(at(favorites, "imports")) {
        let raw = text(at(case, "raw"));
        let read = read_favorite_export_file(&raw);
        // Stated difference: a name the protocol has keeps its number, where
        // the TypeScript without a keyboard reads KC_NO.
        let recorded = has(case, "spelled").unwrap_or_else(|| at(case, "result"));
        let Some(expected) = has(recorded, "ok") else {
            assert!(matches!(read, Err(FavoriteTransferError::Json(_))), "{raw}");
            continue;
        };
        if *expected == Value::Null {
            assert!(matches!(read, Err(FavoriteTransferError::InvalidFile)), "{raw}");
            continue;
        }
        let file = read.unwrap_or_else(|e| panic!("{raw}: {e}"));
        assert!(is_valid_fav_export_file(&Value::Object(file.clone())), "{raw}");
        for scope in FavoriteType::ALL {
            let result = favorite_data_for_current(scope, &file);
            let expected = at(at(expected, "current"), scope.name());
            match has(expected, "ok") {
                Some(expected) => {
                    let actual = match result {
                        Ok(data) => object(vec![("data", data)]),
                        Err(error) => object(vec![("error", js_text(&error.to_string()))]),
                    };
                    assert_same(&actual, expected, &format!("{raw} {scope:?}"));
                }
                None => assert!(result.is_err(), "{raw} {scope:?}"),
            }
        }
        assert_same(&plan_value(&plan_favorite_import(&file)), at(expected, "plan"), &raw);
    }
    for case in list(at(favorites, "data")) {
        let ty = favorite_type(at(case, "type"));
        let data = at(case, "data");
        let context = format!("{ty:?} {}", json(data));
        let body = object(vec![("type", js_text(ty.name())), ("data", data.clone())]);
        assert_eq!(is_favorite_data_file(&body, ty), flag(at(case, "isFile")), "{context}");
        let other = object(vec![("type", js_text("x")), ("data", data.clone())]);
        assert_eq!(is_favorite_data_file(&other, ty), flag(at(case, "wrongType")), "{context}");
        assert_eq!(has_valid_fav_keycodes(ty, data), flag(at(case, "validKeycodes")), "{context}");
        let imported = favorite_import_data(ty, Some(6.0), data);
        let imported = imported.map_or(Value::Null, |data| object(vec![("data", data)]));
        assert_same(&imported, at(case, "imported"), &context);
    }
    for case in list(at(favorites, "protocols")) {
        let value = at(case, "value");
        assert_eq!(is_valid_vial_protocol(value), flag(at(case, "local")), "{}", json(value));
        assert_eq!(is_valid_hub_vial_protocol(value), flag(at(case, "hub")), "{}", json(value));
    }
}

/// The text `saved` with the properties the TypeScript writes in its order, so
/// that the two can be compared: the crate keeps the order of the stored file
/// and the properties it does not know, which the TypeScript does not.
fn as_typescript(saved: &str, typescript: &str, context: &str) -> String {
    let (ours, theirs) = (parse(saved), parse(typescript));
    let (ours, theirs) = (ours.as_object().unwrap(), theirs.as_object().unwrap());
    for (key, _) in ours.iter() {
        assert!(theirs.contains_key(&key.to_string_lossy()) || *key == *"unknownField", "{key:?}: {context}");
    }
    let ordered = theirs
        .iter()
        .filter_map(|(key, _)| ours.get(&key.to_string_lossy()).map(|v| (key.clone(), v.clone())));
    json(&Value::Object(ordered.collect()))
}

/// `value` without the properties `keys`.
fn without(value: &Value, keys: &[&str]) -> String {
    let kept = value.as_object().unwrap().iter().filter(|(key, _)| !keys.iter().any(|k| **key == **k));
    json(&Value::Object(kept.map(|(k, v)| (k.clone(), v.clone())).collect()))
}

#[test]
fn settings_files() {
    let fixture = fixture("pure.json");
    let settings = at(&fixture, "settings");
    let now = number(at(settings, "now")) as i64;
    let d = list(at(settings, "defaults"));
    let defaults = DevicePrefsDefaults {
        keyboard_layout: text(&d[0]).into(),
        auto_advance: flag(&d[1]),
        layer_panel_open: flag(&d[2]),
        basic_view_type: text(&d[3]),
        split_key_mode: text(&d[4]),
        quick_select: flag(&d[5]),
    };
    let saved = |s: &PipetteSettings| settings_to_save(s, now).to_json();
    let (mut valid, mut invalid) = (0, 0);
    let odd = at(settings, "odd");
    for case in list(at(settings, "inputs")).iter().chain([odd]) {
        let input = text(at(case, "text"));
        let stored = parse(&input);
        let parsed = parse_pipette_settings(&input);
        let prefs = validate_ipc_prefs(Some(&stored), &defaults);
        assert_same(&prefs.map_or(Value::Null, |p| p.to_value()), at(case, "prefs"), &input);
        assert_eq!(is_valid_prefs(&stored), *at(case, "normalized") != Value::Null, "{input}");

        // Only text that is no object is no settings file.
        if stored.as_object().is_none() {
            assert!(parsed.is_none(), "{input}");
            continue;
        }
        let parsed = parsed.unwrap_or_else(|| panic!("{input}"));
        assert_text(&parsed.to_json(), &input, &input);
        let readable = readable_settings(&stored).unwrap();
        assert_text(&json(&readable), &text(at(case, "readable")), &input);

        let written = saved(&parsed);
        match at(case, "saved") {
            // What the TypeScript refuses is written back as it was.
            Value::Null => {
                let added: Vec<&str> = ["_rev", "layerNames"]
                    .into_iter()
                    .filter(|key| has(&stored, key).is_none())
                    .chain(["_updatedAt"])
                    .collect();
                assert_text(&without(&parse(&written), &added), &without(&stored, &["_updatedAt"]), &input);
                invalid += 1;
            }
            expected => {
                let expected = text(expected);
                assert_text(&as_typescript(&written, &expected, &input), &expected, &input);
                // A file the TypeScript wrote is written back byte for byte.
                assert_text(&saved(&parse_pipette_settings(&expected).unwrap()), &expected, &input);
                valid += 1;
            }
        }
    }
    assert!(valid > 200 && invalid > 200, "{valid} valid and {invalid} invalid inputs");
    for case in list(at(settings, "merges")) {
        let base = parse_pipette_settings(&text(at(case, "base"))).unwrap();
        let patch = at(case, "patch").as_object().unwrap();
        let context = json(at(case, "patch"));
        let expected = text(at(case, "result"));
        assert_text(
            &as_typescript(&saved(&merge_defined(&base, patch)), &expected, &context),
            &expected,
            &context,
        );
    }
    for case in list(at(settings, "newBases")) {
        let config = at(case, "config");
        let fresh =
            new_settings_base(has(config, "defaultKeyboardLayout"), has(config, "defaultAutoAdvance"));
        let patch = parse(r#"{"keymapScale":1.5}"#);
        let merged = merge_defined(&fresh, patch.as_object().unwrap());
        assert_text(&saved(&merged), &text(at(case, "result")), &json(config));
    }
}

#[test]
fn a_patch_keeps_what_it_does_not_change() {
    let fixture = fixture("pure.json");
    let settings = at(&fixture, "settings");
    let odd = at(settings, "odd");
    assert_eq!(*at(odd, "normalized"), Value::Null, "the TypeScript reads this file");
    let file = text(at(odd, "text"));
    let now = number(at(settings, "now")) as i64;
    let new_file = || new_settings_base(None, Some(&Value::Bool(true)));
    let patched = |content: Option<&str>, patch: &str| {
        let patch = parse(patch).as_object().unwrap().clone();
        patch_settings_text(content, new_file, |_| patch, now)
    };
    let stamp = parse(&patched(Some(&file), "{}").unwrap());
    let stamp = format!(r#""_updatedAt":"{}""#, text(at(&stamp, "_updatedAt")));
    let old_stamp = r#""_updatedAt":"2025-01-01T00:00:00.000Z""#;
    let expect = |from: &str, to: &str| {
        assert_eq!(file.matches(from).count(), 1, "{from}");
        file.replace(from, to).replace(old_stamp, &stamp)
    };

    let written = patched(Some(&file), r#"{"layerPanelOpen":true}"#).unwrap();
    assert_text(&written, &expect(r#""layerPanelOpen":false"#, r#""layerPanelOpen":true"#), "unrelated");

    // Changing an odd field replaces its value alone.
    let written = patched(Some(&file), r#"{"splitKeyMode":"flat"}"#).unwrap();
    assert_text(&written, &expect(r#""splitKeyMode":"thirds""#, r#""splitKeyMode":"flat""#), "odd field");

    // A change of one part of the analyze settings leaves the others.
    let written = patched(Some(&file), r#"{"analyze":{"goalKeystrokes":200}}"#).unwrap();
    assert_text(&written, &expect(r#""goalKeystrokes":100"#, r#""goalKeystrokes":200"#), "analyze");

    // A writer that lays its changes over the stored filters replaces them
    // whole; what it did not change is accepted as it was.
    let change = |base: &PipetteSettings| {
        let analyze = base.get("analyze").and_then(Value::as_object).unwrap();
        let filters = json(analyze.get("filters").unwrap());
        let filters = parse(&filters.replace(r#""mode":"count""#, r#""mode":"speed""#));
        let patch = object(vec![("analyze", object(vec![("filters", filters)]))]);
        patch.as_object().unwrap().clone()
    };
    let written = patch_settings_text(Some(&file), new_file, change, now).unwrap();
    assert_text(&written, &expect(r#""mode":"count""#, r#""mode":"speed""#), "filters");

    // A list may keep the odd item it had, at its place.
    let written = patched(Some(&file), r#"{"layerNames":["Base",5,"Nav"]}"#).unwrap();
    assert_text(&written, &expect(r#"["Base",5,"Fn"]"#, r#"["Base",5,"Nav"]"#), "names");

    // A change cannot bring in a value that does not follow the rules.
    for patch in [
        r#"{"splitKeyMode":"halves"}"#,
        r#"{"layerNames":[5,"Base"]}"#,
        r#"{"analyze":{"filters":{"heatmap":{"normalization":"rank"}}}}"#,
        r#"{"analyze":{"goalDays":-1}}"#,
    ] {
        assert_eq!(patched(Some(&file), patch), Err(InvalidSettings), "{patch}");
    }

    // Without an object there is nothing to keep.
    let fresh = patched(None, r#"{"keymapScale":1.5}"#).unwrap();
    for content in ["", "{", "[1]", "null", r#""text""#] {
        assert_text(&patched(Some(content), r#"{"keymapScale":1.5}"#).unwrap(), &fresh, content);
    }
}

#[test]
fn an_entry_of_a_collection_is_judged_by_itself() {
    let fixture = fixture("pure.json");
    let settings = at(&fixture, "settings");
    let file = text(at(at(settings, "odd"), "text"));
    let now = number(at(settings, "now")) as i64;
    let patched = |patch: &str| {
        let patch = parse(patch).as_object().unwrap().clone();
        patch_settings_text(Some(&file), || new_settings_base(None, None), |_| patch, now)
    };
    let stamp = parse(&patched("{}").unwrap());
    let stamp = format!(r#""_updatedAt":"{}""#, text(at(&stamp, "_updatedAt")));
    let expect = |from: &str, to: &str| {
        assert_eq!(file.matches(from).count(), 1, "{from}");
        file.replace(from, to).replace(r#""_updatedAt":"2025-01-01T00:00:00.000Z""#, &stamp)
    };

    // A writer gives what it read, which lacks the odd entry, or what is
    // stored, which has it. Either way the odd entry stays where it is.
    let finger = r#""0,1":"left-index""#;
    let more = r#""0,1":"left-index","0,2":"right-index""#;
    let entries = r#"{"days":2,"keystrokes":2,"effectiveFrom":"2026-01-01T00:00:00.000Z"}"#;
    let entry = r#"{"days":3,"keystrokes":3,"effectiveFrom":"2026-02-01T00:00:00.000Z"}"#;
    let odd_entry = r#"{"days":1,"keystrokes":1,"effectiveFrom":"never"}"#;
    let cell = r#""0,0":{"row":1,"col":1}"#;
    let cells = r#""0,0":{"row":1,"col":1},"0,1":{"row":2,"col":2}"#;
    let baseline = r#""b":{"kind":"best"}"#;
    let baselines = r#""b":{"kind":"best"},"c":{"kind":"off"}"#;
    let goals = |list: &str| format!(r#"{{"analyze":{{"goalHistory":[{list}]}}}}"#);
    let added = [
        (format!(r#"{{"analyze":{{"fingerAssignments":{{{more}}}}}}}"#), finger, more),
        (format!(r#"{{"analyze":{{"fingerAssignments":{{"0,0":"sixth",{more}}}}}}}"#), finger, more),
        (goals(&format!("{entries},{entry}")), entries, &format!("{entries},{entry}")),
        (goals(&format!("{odd_entry},{entries},{entry}")), entries, &format!("{entries},{entry}")),
        (format!(r#"{{"viewMatrix":{{{cells}}}}}"#), cell, cells),
        (format!(r#"{{"typingTestComparisonBaselines":{{{baselines}}}}}"#), baseline, baselines),
        (r#"{"keycodeTabOrder":["a","b"]}"#.to_owned(), r#"["a",2]"#, r#"["a",2,"b"]"#),
    ];
    for (patch, from, to) in &added {
        assert_text(&patched(patch).unwrap(), &expect(from, to), patch);
    }

    for patch in [
        r#"{"analyze":{"fingerAssignments":{"0,2":"sixth"}}}"#,
        r#"{"analyze":{"fingerAssignments":{"0,0":"seventh"}}}"#,
        r#"{"analyze":{"goalHistory":[{"days":0,"keystrokes":1,"effectiveFrom":"never"}]}}"#,
        r#"{"viewMatrix":{"y":{"row":0,"col":0}}}"#,
        r#"{"typingTestComparisonBaselines":{"c":{"kind":"later"}}}"#,
        r#"{"keycodeTabOrder":["a",3]}"#,
        r#"{"keycodeTabOrder":["a",2,2]}"#,
    ] {
        assert_eq!(patched(patch), Err(InvalidSettings), "{patch}");
    }

    // Removing the field removes all of it.
    let written = parse(&patched(r#"{"viewMatrix":null}"#).unwrap());
    assert_eq!(has(&written, "viewMatrix"), None);
}

#[test]
fn a_written_file_has_the_fields_the_typescript_needs() {
    let fixture = fixture("pure.json");
    let now = number(at(at(&fixture, "settings"), "now")) as i64;
    let stamp = |written: &str| text(at(&parse(written), "_updatedAt"));
    let patch = |_: &PipetteSettings| parse(r#"{"keymapScale":1.5}"#).as_object().unwrap().clone();
    let patched = |content: &str, layout: &str, auto_advance: Option<bool>| {
        let new_file = || {
            let layout = Value::from(layout);
            new_settings_base(Some(&layout), auto_advance.map(Value::Bool).as_ref())
        };
        patch_settings_text(Some(content), new_file, patch, now).unwrap()
    };

    let lacking = r#"{"_rev":1,"layerNames":["a"],"viewMode":"split"}"#;
    let written = patched(lacking, "dvorak", Some(false));
    let expected = format!(
        r#"{{"_rev":1,"keyboardLayout":"dvorak","autoAdvance":false,"keymapScale":1.5,"layerNames":["a"],"viewMode":"split","_updatedAt":"{}"}}"#,
        stamp(&written)
    );
    assert_text(&written, &expected, lacking);
    // The odd value kept in the file is what the TypeScript still refuses.
    let without_odd = written.replace(r#""viewMode":"split","#, "");
    assert!(!is_valid_prefs(&parse(&written)) && is_valid_prefs(&parse(&without_odd)));

    // An app config without a default, and a stored value that is odd.
    let written = patched("{}", "qwerty", None);
    assert_eq!(at(&parse(&written), "autoAdvance"), &Value::Bool(true));
    assert!(is_valid_prefs(&parse(&written)), "{written}");
    let odd = patched(r#"{"keyboardLayout":null,"autoAdvance":"yes"}"#, "dvorak", Some(false));
    assert!(odd.starts_with(r#"{"_rev":1,"keyboardLayout":null,"autoAdvance":"yes","#), "{odd}");
}

#[test]
fn csv_keymap_c_and_names() {
    let fixture = fixture("pure.json");
    let small = at(&fixture, "small");

    let csv = at(small, "csv");
    let headers: Vec<String> = list(at(csv, "headers")).iter().map(text).collect();
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    let rows: Vec<Vec<Option<Value>>> =
        list(at(csv, "rows")).iter().map(|r| list(r).iter().cloned().map(Some).collect()).collect();
    assert_text(&build_csv(&headers, &rows), &text(at(csv, "result")), "csv");
    assert_eq!(build_csv(&[], &[]), text(at(csv, "empty")));

    let keymap_c = at(small, "keymapC");
    let keymap = at(keymap_c, "keymap").as_object().unwrap();
    let encoder_layout = at(keymap_c, "encoderLayout").as_object().unwrap();
    for case in list(at(keymap_c, "cases")) {
        let input = at(case, "input");
        let n = |key: &str| number(at(input, key));
        let result = generate_keymap_c(&KeymapExportInput {
            layers: n("layers"),
            matrix_rows: n("matrixRows"),
            matrix_cols: n("matrixCols"),
            keymap,
            encoder_layout,
            encoder_count: n("encoderCount"),
            serialize_keycode: &|code| format!("K{code}"),
            custom_keycodes: has(input, "customKeycodes"),
        });
        match has(at(case, "result"), "ok") {
            Some(expected) => assert_text(&result.unwrap(), &text(expected), &json(input)),
            None => assert!(result.is_err(), "{}", json(input)),
        }
    }

    let tabs = list(at(small, "fieldKeys"));
    assert_eq!(tabs.len(), QMK_SETTINGS_TABS.len());
    for (tab, recorded) in QMK_SETTINGS_TABS.iter().zip(tabs) {
        assert_eq!(tab.name, text(at(recorded, "name")));
        let fields = list(at(recorded, "fields"));
        assert_eq!(tab.fields.len(), fields.len());
        for (field, recorded) in tab.fields.iter().zip(fields) {
            assert_eq!(field.title, text(at(recorded, "title")));
            assert_eq!(field.i18n_key(), text(at(recorded, "key")));
        }
    }

    let term = |t: TappingTerm| {
        object(vec![("termMs", Value::Number(f64::from(t.term_ms))), ("reported", Value::Bool(t.reported))])
    };
    for case in list(at(small, "tappingTerm")) {
        let values = at(case, "values");
        assert_same(&term(resolve_tapping_term(values.as_object())), at(case, "result"), &json(values));
    }
    for case in list(at(small, "connected")) {
        let uid = match at(case, "uid") {
            Value::Null => None,
            uid => Some(text(uid)),
        };
        let resolved = resolve_connected_tapping_term(
            flag(at(case, "connected")),
            flag(at(case, "file")),
            uid.as_deref(),
            TappingTerm { term_ms: 150, reported: true },
        );
        let actual = resolved.map_or(Value::Null, |(uid, t)| {
            object(vec![
                ("uid", js_text(uid)),
                ("termMs", Value::Number(f64::from(t.term_ms))),
                ("reported", Value::Bool(t.reported)),
            ])
        });
        assert_same(&actual, at(case, "result"), "connected");
    }

    for case in list(at(small, "filenames")) {
        let device = text(at(case, "device"));
        let id = text(at(case, "id"));
        let filename = build_snapshot_filename(&device, "2026-03-15T14-35-29.037Z", &id);
        assert_eq!(filename, text(at(case, "filename")));
        let shown =
            [filename.clone(), format!("{device}.pipette"), filename.replacen(".pipette", ".json", 1)];
        for (name, expected) in shown.iter().zip(list(at(case, "display"))) {
            assert_eq!(snapshot_filename_for_display(name, &id), text(expected), "{name} {id}");
        }
    }
}

#[test]
fn a_paused_run_keeps_its_half_typed_romaji() {
    let defaults = DevicePrefsDefaults {
        keyboard_layout: "qwerty".into(),
        auto_advance: true,
        layer_panel_open: true,
        basic_view_type: "ansi".to_owned(),
        split_key_mode: "split".to_owned(),
        quick_select: false,
    };
    for (stored, kept) in [(r#""hon""#, Some("hon")), ("3", None)] {
        let settings = parse(&format!(
            r#"{{"typingTestMemory":{{"textId":"a","currentWordIndex":1,"currentInput":"","romajiKeystrokes":{stored},
            "wordResults":[],"correctChars":3,"incorrectChars":0,"elapsedMs":10,"wpmHistory":[],
            "savedAt":"2026-01-01T00:00:00.000Z"}}}}"#
        ));
        let prefs = validate_ipc_prefs(Some(&settings), &defaults).unwrap();
        let memory = pipette_js_json::stringify(&prefs.to_value());
        let expected =
            kept.map(|keys| format!(r#""currentInput":"","romajiKeystrokes":"{keys}","wordResults""#));
        match expected {
            Some(expected) => assert!(memory.contains(&expected), "{memory}"),
            None => assert!(!memory.contains("romajiKeystrokes"), "{memory}"),
        }
    }
}
