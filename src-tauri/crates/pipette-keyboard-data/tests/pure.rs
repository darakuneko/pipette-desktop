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
use pipette_keyboard_data::{DevicePrefsDefaults, VilFile, validate_ipc_prefs};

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
    let mut valid = 0;
    for case in list(at(settings, "inputs")) {
        let input = text(at(case, "text"));
        let parsed = parse_pipette_settings(&input);
        match at(case, "normalized") {
            Value::Null => assert!(parsed.is_none(), "{input}"),
            expected => {
                let parsed = parsed.unwrap_or_else(|| panic!("{input}"));
                assert_text(&parsed.to_json(), &text(expected), &input);
                assert_text(&saved(&parsed), &text(at(case, "saved")), &input);
                valid += 1;
            }
        }
        let prefs = validate_ipc_prefs(Some(&parse(&input)), &defaults);
        let actual = prefs.map_or(Value::Null, |p| p.to_value());
        assert_same(&actual, at(case, "prefs"), &input);
    }
    assert!(valid > 200, "{valid} valid inputs");
    for case in list(at(settings, "merges")) {
        let base = parse_pipette_settings(&text(at(case, "base"))).unwrap();
        let patch = at(case, "patch").as_object().unwrap();
        let context = json(at(case, "patch"));
        assert_text(&saved(&merge_defined(&base, patch)), &text(at(case, "result")), &context);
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
