// SPDX-License-Identifier: GPL-2.0-or-later
//! The reads and the plans of the writes against what the web app's tools
//! answered, asked to approve and wrote on the same keyboard states
//! (`tests/fixtures/keyboard.json`, recorded by
//! `scripts/port-goldens/pipette-mcp-tools.ts`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use pipette_js_json::Object;
use pipette_keyboard_data::KeyboardData;
use pipette_keycodes::{KeyboardContext, KeycodeTable};
use pipette_layout::{KeyboardDefinition, parse_definition_layout};
use pipette_session::{DynamicEntry, Keyboard, LightingChange};
use pipette_vial::{DynamicEntryCounts, Lighting};
use serde_json::{Value, json};

use crate::args::as_args;
use crate::json::{from_js, to_js};
use crate::shown::NO_KEYBOARD;
use crate::write::{Act, Plan, entries, keys, layout, lighting, macros, qmk, restore};
use crate::{Result, device, snapshots};

fn fixture() -> Value {
    serde_json::from_str(include_str!("../tests/fixtures/keyboard.json")).unwrap()
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

fn byte(value: &Value) -> u8 {
    u8::try_from(value.as_u64().unwrap()).unwrap()
}

fn object(value: &Value) -> Object {
    to_js(value).as_object().unwrap().clone()
}

fn list(value: &Value) -> Vec<pipette_js_json::Value> {
    value.as_array().unwrap().iter().map(to_js).collect()
}

/// The keyboard a state of the fixture describes, as the session would hold
/// it.
fn keyboard(state: &Value) -> Keyboard {
    let definition = to_js(&state["definition"]);
    let data = KeyboardData {
        is_dummy: false,
        via_protocol: number(&state["viaProtocol"]),
        vial_protocol: number(&state["vialProtocol"]),
        uid: state["uid"].as_str().unwrap().into(),
        definition: Some(definition.clone()),
        layers: u32::from(byte(&state["layers"])),
        rows: number(&state["rows"]),
        cols: number(&state["cols"]),
        keymap: object(&state["keymap"]),
        encoder_layout: object(&state["encoderLayout"]),
        encoder_count: u32::from(byte(&state["encoderCount"])),
        layout_options: number(&state["layoutOptions"]),
        macro_count: usize::from(byte(&state["macroCount"])),
        macro_buffer_size: usize::from(byte(&state["macroBufferSize"])),
        macro_buffer: state["macroBuffer"].as_array().unwrap().iter().map(number).collect(),
        parsed_macros: None,
        tap_dance_entries: list(&state["tapDanceEntries"]),
        combo_entries: list(&state["comboEntries"]),
        key_override_entries: list(&state["keyOverrideEntries"]),
        alt_repeat_key_entries: list(&state["altRepeatKeyEntries"]),
        feature_flags: number(&state["dynamicCounts"]["featureFlags"]),
        supported_qsids: state["supportedQsids"].as_array().unwrap().iter().map(number).collect(),
        qmk_settings_values: object(&state["qmkSettingsValues"]),
        layer_names: state["layerNames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap().into())
            .collect(),
        unlocked: Some(true),
    };
    let counts = &state["dynamicCounts"];
    let counts = DynamicEntryCounts {
        tap_dance: byte(&counts["tapDance"]),
        combo: byte(&counts["combo"]),
        key_override: byte(&counts["keyOverride"]),
        alt_repeat_key: byte(&counts["altRepeatKey"]),
        feature_flags: 0,
    };
    let table = KeycodeTable::for_keyboard(&KeyboardContext {
        vial_protocol: 6,
        layers: data.layers,
        macro_count: u32::try_from(data.macro_count).unwrap(),
        tap_dance_count: u32::from(counts.tap_dance),
        custom_keycodes: None,
        midi: String::new(),
        supported_features: ["persistent_default_layer", "repeat_key"].map(str::to_owned).into(),
    })
    .unwrap();
    let layout = parse_definition_layout(&KeyboardDefinition::from_value(definition)).unwrap();
    let values = &state["lighting"];
    let lighting = Lighting {
        backlight_brightness: byte(&values["backlightBrightness"]),
        backlight_effect: byte(&values["backlightEffect"]),
        rgblight_brightness: byte(&values["rgblightBrightness"]),
        rgblight_effect: byte(&values["rgblightEffect"]),
        rgblight_effect_speed: byte(&values["rgblightEffectSpeed"]),
        rgblight_hue: byte(&values["rgblightHue"]),
        rgblight_sat: byte(&values["rgblightSat"]),
        vialrgb_version: values["vialRGBVersion"].as_u64().map(|v| u16::try_from(v).unwrap()),
        vialrgb_max_brightness: byte(&values["vialRGBMaxBrightness"]),
        vialrgb_supported: values["vialRGBSupported"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| u16::from(byte(m)))
            .collect(),
        vialrgb_mode: u16::from(byte(&values["vialRGBMode"])),
        vialrgb_speed: byte(&values["vialRGBSpeed"]),
        vialrgb_hue: byte(&values["vialRGBHue"]),
        vialrgb_sat: byte(&values["vialRGBSat"]),
        vialrgb_val: byte(&values["vialRGBVal"]),
    };
    Keyboard {
        data,
        table,
        layout: Arc::new(layout.layout.unwrap()),
        lighting,
        dynamic_counts: counts,
        connection_warning: None,
        unlock_keys: Vec::new(),
        sideloaded: None,
    }
}

/// The calls of the web app's writers that the act stands for.
fn calls(act: &Act, uid: &str) -> Vec<Value> {
    match act {
        Act::Keys(writes) => {
            let entries: Vec<Value> = writes
                .iter()
                .map(|w| json!({ "layer": w.layer, "row": w.row, "col": w.col, "keycode": w.keycode }))
                .collect();
            vec![json!(["setKeysBulk", entries])]
        }
        Act::LayerName { layer, name } => vec![json!(["setLayerName", layer, name])],
        Act::Fingers(assignments) => {
            let assignments = from_js(&pipette_js_json::Value::Object(assignments.clone()));
            vec![json!(["pipetteSettingsPatch", uid, { "analyze": { "fingerAssignments": assignments } }])]
        }
        Act::Entry { index, entry } => vec![match entry {
            DynamicEntry::TapDance(e) => json!(["setTapDanceEntry", index, e]),
            DynamicEntry::Combo(e) => json!(["setComboEntry", index, e]),
            DynamicEntry::KeyOverride(e) => json!(["setKeyOverrideEntry", index, e]),
            DynamicEntry::AltRepeatKey(e) => json!(["setAltRepeatKeyEntry", index, e]),
        }],
        Act::Encoder(w) => vec![json!(["setEncoder", w.layer, w.index, w.direction, w.keycode])],
        Act::LayoutOptions(packed) => vec![json!(["setLayoutOptions", packed])],
        Act::Macros { buffer, .. } => vec![json!(["setMacroBuffer", buffer])],
        Act::Qmk { qsid, data } => vec![json!(["qmkSettingsSet", qsid, data])],
        Act::Lighting(changes) => {
            let mut calls: Vec<Value> = changes
                .iter()
                .map(|change| match *change {
                    LightingChange::BacklightBrightness(v) => json!(["setBacklightBrightness", v]),
                    LightingChange::BacklightEffect(v) => json!(["setBacklightEffect", v]),
                    LightingChange::RgblightBrightness(v) => json!(["setRgblightBrightness", v]),
                    LightingChange::RgblightEffect(v) => json!(["setRgblightEffect", v]),
                    LightingChange::RgblightEffectSpeed(v) => json!(["setRgblightEffectSpeed", v]),
                    LightingChange::RgblightColor { hue, sat } => json!(["setRgblightColor", hue, sat]),
                    LightingChange::VialRgb { mode, speed, hue, sat, val } => {
                        json!(["setVialRGB", mode, speed, hue, sat, val])
                    }
                    other => panic!("a change the web app does not make: {other:?}"),
                })
                .collect();
            calls.push(json!(["saveLighting"]));
            calls
        }
        Act::Restore { file, .. } => vec![json!(["applyVilFile", from_js(&file.to_value())])],
    }
}

/// The calls the web app made, without what only its page needs.
fn recorded(writes: &Value) -> Vec<Value> {
    writes
        .as_array()
        .unwrap()
        .iter()
        .filter(|call| call[0] != "updateQmkSettingsValue")
        .map(|call| {
            // The bulk write's second argument stops it part way.
            if call[0] == "setKeysBulk" { json!(["setKeysBulk", call[1]]) } else { call.clone() }
        })
        .collect()
}

fn plan(fixture: &Value, case: &Value, keyboard: &Keyboard) -> Result<Plan> {
    let args = as_args(&case["args"])?;
    let entry = |kind| entries::set_entry(kind, &args, keyboard);
    match case["tool"].as_str().unwrap() {
        "set_keys" => keys::set_keys(&args, keyboard),
        "set_layer_name" => keys::set_layer_name(&args, keyboard),
        "set_finger_assignment" => {
            keys::set_finger_assignment(&args, keyboard, &object(&fixture["settings"]))
        }
        "set_combo" => entry(entries::Kind::Combo),
        "set_tap_dance" => entry(entries::Kind::TapDance),
        "set_key_override" => entry(entries::Kind::KeyOverride),
        "set_alt_repeat_key" => entry(entries::Kind::AltRepeatKey),
        "set_macro" => macros::set_macro(&args, keyboard),
        "set_qmk_setting" => qmk::set_qmk_setting(&args, keyboard),
        "set_lighting" => lighting::set_lighting(&args, keyboard),
        "set_encoder" => layout::set_encoder(&args, keyboard),
        "set_layout_options" => layout::set_layout_options(&args, keyboard),
        "restore_snapshot" => {
            let Some(id) = args.get("id").and_then(Value::as_str) else {
                return Err("id is required (see list_snapshots or list_backups)".into());
            };
            if args.get("source").is_some() {
                return Err("source must be snapshot or backup".into());
            }
            let text = fixture["snapshots"][id].as_str().ok_or("Entry not found")?;
            restore::restore(id, restore::Source::Snapshot, text, keyboard)
        }
        other => panic!("no plan for {other}"),
    }
}

fn read(fixture: &Value, case: &Value, keyboard: Option<&Keyboard>, name: &str) -> Option<Result<Value>> {
    let tool = case["tool"].as_str().unwrap();
    if tool == "get_status" {
        return Some(Ok(device::status(keyboard.map(|k| (k, name)))));
    }
    if !(tool.starts_with("get_") || tool == "diff_snapshot") {
        return None;
    }
    let args = &case["args"];
    Some((|| {
        let id = if tool == "diff_snapshot" {
            let id = args.get("id").and_then(Value::as_str);
            Some(id.ok_or("id is required (see list_snapshots)")?)
        } else {
            None
        };
        if tool == "get_keymap" {
            // Its arguments are read before the keyboard is asked for.
            crate::args::optional_int(&as_args(args)?, "layer", 0, 31)?;
        }
        let keyboard = keyboard.ok_or(NO_KEYBOARD)?;
        match tool {
            "get_keymap" => device::keymap(args, keyboard),
            "get_dynamic_entries" => Ok(device::dynamic_entries(keyboard)),
            "get_macros" => Ok(device::macros(keyboard)),
            "get_qmk_settings" => Ok(device::qmk_settings(keyboard)),
            "get_lighting" => Ok(device::lighting(keyboard)),
            "get_encoders" => Ok(device::encoders(keyboard)),
            "get_layout_options" => Ok(device::layout_options(keyboard)),
            "diff_snapshot" => {
                let id = id.unwrap_or_default();
                let text = fixture["snapshots"][id].as_str().ok_or("Entry not found")?;
                snapshots::differences(keyboard, id, text)
            }
            other => panic!("no read for {other}"),
        }
    })())
}

/// What the case answered here, in the web app's shape.
fn answer(fixture: &Value, case: &Value) -> Value {
    let state = case["state"].as_str().map(|name| &fixture["states"][name]);
    let board = state.map(keyboard);
    let name = state.and_then(|s| s["deviceName"].as_str()).unwrap_or_default();
    let tool = case["tool"].as_str().unwrap();
    if let Some(result) = read(fixture, case, board.as_ref(), name) {
        return match result {
            Ok(result) => json!({ "response": { "result": result }, "writes": [] }),
            Err(error) => json!({ "response": { "error": error }, "writes": [] }),
        };
    }
    let Some(board) = board else {
        return json!({ "response": { "error": NO_KEYBOARD }, "writes": [] });
    };
    let plan = match plan(fixture, case, &board) {
        Ok(plan) => plan,
        Err(error) => return json!({ "response": { "error": error }, "writes": [] }),
    };
    if !plan.has_changes {
        return json!({ "response": { "result": { "changed": false } }, "writes": [] });
    }
    let mut result = json!({ "changed": true });
    result.as_object_mut().unwrap().extend(plan.summary.clone());
    assert_eq!(plan.request.tool, tool);
    json!({
        "response": { "result": result },
        "request": plan.request,
        "writes": calls(&plan.act, &board.uid()),
    })
}

#[test]
fn the_keyboard_tools_answer_ask_and_write_as_the_web_app_does() {
    let fixture = fixture();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() > 100);
    let mut differences = Vec::new();
    for case in cases {
        let mut expected = json!({ "response": case["response"], "writes": recorded(&case["writes"]) });
        if let Some(request) = case.get("request") {
            expected["request"] = request.clone();
        }
        let actual = answer(&fixture, case);
        if actual != expected {
            differences.push(format!(
                "{} {} on {}\n  web:  {expected}\n  here: {actual}",
                case["tool"], case["args"], case["state"]
            ));
        }
    }
    assert!(differences.is_empty(), "{} differ:\n{}", differences.len(), differences.join("\n"));
}
