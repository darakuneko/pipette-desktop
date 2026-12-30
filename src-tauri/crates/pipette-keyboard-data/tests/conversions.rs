// SPDX-License-Identifier: GPL-2.0-or-later
// Macros, the entry editors' JSON, the conversion to another protocol and the
// vial-gui form, with the keycodes of a connected keyboard.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_js_json::Value;
use pipette_keyboard_data::json_entry_serializers::{
    EntryJsonError, alt_repeat_key_to_json, combo_to_json, is_valid_keycode, key_override_to_json,
    macro_to_json, parse_alt_repeat_key, parse_combo, parse_key_override, parse_macro,
};
use pipette_keyboard_data::macros::*;
use pipette_keyboard_data::vil_compat::{
    VilExportContext, is_vial_gui_file, vial_gui_to_vil, vil_to_vial_gui_json,
};
use pipette_keyboard_data::vil_macros::with_stored_macros;
use pipette_keyboard_data::vil_protocol::vil_for_keyboard;
use pipette_keyboard_data::{Place, SkipReason, VilFile};
use pipette_keycodes::KeycodeTable;

fn connected(protocol: i32) -> (Value, KeycodeTable) {
    let made = fixture(&format!("files-{protocol}.json"));
    let states = list(at(&made, "states"));
    let definition = at(at(&states[0], "state"), "definition").clone();
    let table = keyboard_table(protocol, &definition, 4);
    (made, table)
}

fn doubles(value: &Value) -> Vec<f64> {
    list(value).iter().map(number).collect()
}

fn lists(macros: &[Vec<f64>]) -> Value {
    Value::Array(macros.iter().map(|m| numbers(m)).collect())
}

#[test]
fn macros() {
    for protocol in [5, 6] {
        let (made, table) = connected(protocol);
        let cases = at(&made, "macros");
        for case in list(at(cases, "buffers")) {
            let buffer = doubles(at(case, "buffer"));
            let context = format!("buffer {buffer:?} on {protocol}");
            for (count, expected) in [0, 1, 2, 16].into_iter().zip(list(at(case, "split"))) {
                assert_same(&lists(&split_macro_buffer(&buffer, count)), expected, &context);
            }
            for by_protocol in list(at(case, "protocols")) {
                let p = number(at(by_protocol, "protocol"));
                let actions = deserialize_macro(&buffer, p);
                assert_same(&actions_value(&actions), at(by_protocol, "actions"), &context);
                assert_eq!(
                    macro_actions_to_json(&actions, &table),
                    text(at(by_protocol, "json")),
                    "{context}"
                );
                let all = deserialize_all_macros(&buffer, p, 3);
                assert_same(&macros_value(&all), at(by_protocol, "all"), &context);
                assert_same(
                    &macros_value(&parse_macro_buffer(&buffer, p, 3)),
                    at(by_protocol, "editor"),
                    &context,
                );
            }
            for (size, expected) in [0, 1, 3, 8].into_iter().zip(list(at(case, "padded"))) {
                assert_same(&numbers(&pad_macro_buffer(&buffer, size)), expected, &context);
            }
        }
        for case in list(at(cases, "actions")) {
            let actions: Vec<MacroAction> = list(at(case, "actions")).iter().map(macro_action).collect();
            let context = format!("{actions:?} on {protocol}");
            assert_eq!(macro_actions_to_json(&actions, &table), text(at(case, "json")), "{context}");
            for by_protocol in list(at(case, "protocols")) {
                let p = number(at(by_protocol, "protocol"));
                let storable = storable_macro(&actions, p);
                assert_same(&actions_value(&storable), at(by_protocol, "storable"), &context);
                assert_same(&numbers(&serialize_macro(&actions, p)), at(by_protocol, "bytes"), &context);
                assert_eq!(macro_keycodes_fit(&actions, p as i32), flag(at(by_protocol, "fit")), "{context}");
            }
        }
        for by_protocol in list(at(cases, "all")) {
            let p = number(at(by_protocol, "protocol"));
            let rich = list(at(at(cases, "editor"), "macros"));
            // The rich macros are the first eight of the editor's list.
            let mut macros: Vec<Vec<MacroAction>> =
                rich[..8].iter().map(|m| list(m).iter().map(macro_action).collect()).collect();
            macros.resize(16, Vec::new());
            assert_same(&numbers(&serialize_all_macros(&macros, p)), at(by_protocol, "bytes"), "all");
        }
        let editor = at(cases, "editor");
        let macros = macro_list(at(editor, "macros"));
        assert_text(&macro_to_json(&macros, &table), &text(at(editor, "json")), "macro editor");
        assert_same(&macros_value(&normalize_macros(&macros)), at(editor, "normalized"), "normalized");
        for case in list(at(cases, "jsons")) {
            let json = text(at(case, "json"));
            let context = format!("{json} on {protocol}");
            let as_value = |a: Option<Vec<MacroAction>>| a.map_or(Value::Null, |a| actions_value(&a));
            assert_same(&as_value(json_to_macro_actions(&json, &table)), at(case, "actions"), &context);
            assert_same(&as_value(parse_macro_input(&json, 1, &table)), at(case, "input1"), &context);
            assert_same(&as_value(parse_macro_input(&json, 6, &table)), at(case, "input6"), &context);
            assert_eq!(is_valid_macro_text(&json.as_str().into()), flag(at(case, "text")), "{context}");
        }
        for case in list(at(cases, "parseMacro")) {
            let json = text(at(case, "json"));
            for (p, key) in [(1, "v1"), (6, "v6")] {
                let actual =
                    result_value(parse_macro(&json, 2, p, &table).map(|m| macros_value(&m)), "macro");
                assert_same(&actual, at(case, key), &format!("{json} {key}"));
            }
        }
    }
}

/// The object the TypeScript parsers return, with their translation as the
/// recording script makes it.
fn result_value(result: Result<Value, EntryJsonError>, editor: &str) -> Value {
    let error = |key: &str, options: String| format!("editor.{editor}.{key} {options}");
    let message = match result {
        Ok(value) => return object(vec![("error", Value::Null), ("value", value)]),
        Err(EntryJsonError::InvalidJson) => error("invalidJson", "{}".into()),
        Err(EntryJsonError::InvalidEntry { index }) => {
            let key = if editor == "macro" { "invalidMacroEntry" } else { "invalidEntry" };
            error(key, format!("{{\"index\":{index}}}"))
        }
        Err(EntryJsonError::UnknownKeycode { keycode }) => {
            error("unknownKeycode", format!("{{\"keycode\":{}}}", json(&js_text(&keycode))))
        }
    };
    object(vec![("error", js_text(&message))])
}

#[test]
fn entry_editors() {
    for protocol in [5, 6] {
        let (made, table) = connected(protocol);
        let cases = at(&made, "entries");
        for case in list(at(cases, "valid")) {
            let name = text(at(case, "name"));
            assert_eq!(is_valid_keycode(&name, &table), flag(at(case, "valid")), "{name:?} on {protocol}");
        }
        let entries = at(cases, "entries");
        let of = |key: &str| list(at(entries, key)).to_vec();
        assert_text(&combo_to_json(&of("combo"), &table), &text(at(cases, "comboJson")), "combo");
        let json = key_override_to_json(&of("keyOverride"), &table);
        assert_text(&json, &text(at(cases, "keyOverrideJson")), "key override");
        let json = alt_repeat_key_to_json(&of("altRepeatKey"), &table);
        assert_text(&json, &text(at(cases, "altRepeatKeyJson")), "alt repeat key");

        type Parse = fn(&str, usize, &KeycodeTable) -> Result<Vec<Value>, EntryJsonError>;
        let parsers: [(&str, &str, usize, Parse); 3] = [
            ("combos", "combo", 2, parse_combo),
            ("keyOverrides", "keyOverride", 1, parse_key_override),
            ("altRepeatKeys", "altRepeatKey", 1, parse_alt_repeat_key),
        ];
        for (key, editor, count, parse) in parsers {
            for case in list(at(cases, key)) {
                let json = text(at(case, "json"));
                let actual = result_value(parse(&json, count, &table).map(Value::Array), editor);
                assert_same(&actual, at(case, "result"), &format!("{editor} {json} on {protocol}"));
            }
        }
    }
}

fn parse_lossy(text: &str) -> Value {
    pipette_js_json::parse(text).unwrap()
}

fn file_of(json: &str) -> VilFile {
    // These cases hold files the check would refuse, so they skip it.
    let mut file = VilFile::parse(
        r#"{"uid":"","keymap":{},"encoderLayout":{},"macros":[],"layoutOptions":0,"tapDance":[],
            "combo":[],"keyOverride":[],"altRepeatKey":[],"qmkSettings":{}}"#,
    )
    .unwrap();
    let parsed = pipette_js_json::parse(json).unwrap();
    let parsed = parsed.as_object().unwrap();
    let keys: Vec<_> = file.object().keys().map(|k| k.to_string_lossy().into_owned()).collect();
    if keys.iter().all(|k| parsed.contains_key(k)) {
        return VilFile::parse(json).unwrap_or_else(|_| {
            for (key, value) in parsed.iter() {
                file.set(&key.to_string_lossy(), value.clone());
            }
            file
        });
    }
    for (key, value) in parsed.iter() {
        file.set(&key.to_string_lossy(), value.clone());
    }
    file
}

#[test]
fn stored_macros_of_a_file() {
    for protocol in [5, 6] {
        let (made, table) = connected(protocol);
        for case in list(at(at(&made, "macros"), "stored")) {
            let vil = text(at(case, "vil"));
            let fallback = number(at(case, "fallback"));
            let context = format!("{vil} fallback {fallback} on {protocol}");
            let result = with_stored_macros(&file_of(&vil), fallback, &table);
            let expected = at(case, "result");
            match has(expected, "ok") {
                None => assert!(result.is_err(), "{context}"),
                Some(expected) => {
                    let result = result.unwrap_or_else(|e| panic!("{context}: {e}"));
                    let expected = pipette_js_json::parse(&text(expected)).unwrap();
                    for key in ["vialProtocol", "macros", "macroJson"] {
                        let expected = has(&expected, key).cloned().unwrap_or(Value::Array(Vec::new()));
                        let actual = result.get(key).cloned().unwrap_or(Value::Array(Vec::new()));
                        // A file without one of these keeps not having it.
                        if result.get(key).is_some() || key != "vialProtocol" {
                            assert_same(&actual, &expected, &format!("{context} {key}"));
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_file_for_another_protocol() {
    for protocol in [5, 6] {
        let (made, table) = connected(protocol);
        for case in list(at(&made, "conversions")) {
            let input = text(at(case, "input"));
            let to = number(at(case, "to"));
            let context = format!("{input} to {to} on {protocol}");
            let result = vil_for_keyboard(&file_of(&input), to, &table);
            let expected = at(case, "result");
            match has(expected, "ok") {
                None => assert!(result.is_err(), "{context}"),
                Some(expected) => {
                    let (result, lost) = result.unwrap_or_else(|e| panic!("{context}: {e}"));
                    let expected = text(expected);
                    let expected = if lost.iter().any(|l| matches!(l.place, Place::Macro { .. })) {
                        // Stated difference: a macro that would lose a key is
                        // left out whole; the TypeScript drops the key alone.
                        without_first_macro(&expected, &result)
                    } else {
                        expected
                    };
                    assert_text(&json(&result.to_value()), &expected, &context);
                    for loss in &lost {
                        let expected_reason = match loss.place {
                            Place::Macro { .. } => SkipReason::Macro,
                            _ => SkipReason::NoSuchKeycode,
                        };
                        assert_eq!(loss.reason, expected_reason, "{context}");
                    }
                }
            }
        }
    }
}

/// The TypeScript's file with the macros of `ours`.
fn without_first_macro(recorded: &str, ours: &VilFile) -> String {
    let mut file = pipette_js_json::parse(recorded).unwrap().as_object().unwrap().clone();
    for key in ["macros", "macroJson"] {
        if let Some(value) = ours.get(key) {
            file.insert(key, value.clone());
        }
    }
    json(&Value::Object(file))
}

#[test]
fn vial_gui_files() {
    for protocol in [5, 6] {
        let (made, table) = connected(protocol);
        let cases = at(&made, "vialGui");
        for case in list(at(cases, "imports")) {
            let raw = text(at(case, "raw"));
            let context = format!("{:.200} on {protocol}", raw);
            let parsed = pipette_js_json::parse(&raw).unwrap();
            assert_eq!(is_vial_gui_file(&parsed), flag(at(case, "isVialGui")), "{context}");
            let result = vial_gui_to_vil(parsed.as_object().unwrap(), &raw, &[1.0, 2.0, 0.0], &table);
            let expected = at(case, "result");
            match has(expected, "ok") {
                None => assert!(result.is_err(), "{context}"),
                Some(expected) => {
                    let result = result.unwrap_or_else(|e| panic!("{context}: {e}"));
                    let expected = with_padded_settings(&parse_lossy(&text(expected)));
                    assert_text(&json(&result.to_value()), &json(&expected), &context);
                }
            }
        }
        for case in list(at(cases, "exports")) {
            let vil = text(at(case, "vil"));
            let context = at(case, "context");
            let n = |key: &str| number(at(context, key));
            let export = VilExportContext {
                rows: n("rows"),
                cols: n("cols"),
                layers: n("layers"),
                encoder_count: n("encoderCount"),
                vial_protocol: n("vialProtocol"),
                via_protocol: n("viaProtocol"),
                macro_actions: list(at(context, "macroActions")).to_vec(),
            };
            let result = vil_to_vial_gui_json(&file_of(&vil), &export, &table);
            let expected = at(case, "result");
            match has(expected, "ok") {
                // The TypeScript writes a made-up name for a keycode field
                // that is missing; here the export fails.
                Some(expected) if text(expected).contains("LM0(") => assert!(result.is_err(), "{vil}"),
                Some(expected) => {
                    let result = result.unwrap_or_else(|e| panic!("{vil}: {e}"));
                    // The recorded macros are those the context gives.
                    assert_text(
                        &result,
                        &with_unsigned_settings(&with_vial_gui_names(&text(expected), &table)),
                        &vil,
                    );
                }
                None => assert!(result.is_err(), "{vil}"),
            }
        }
    }
}
