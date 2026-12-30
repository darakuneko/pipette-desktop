// SPDX-License-Identifier: GPL-2.0-or-later
//! The recorded fixtures, read without losing property order or number
//! format, and the states they hold.

#![allow(dead_code)]

use std::collections::HashSet;
use std::path::Path;

use pipette_js_json::{JsString, Object, Value};
use pipette_keyboard_data::vial_gui_names::vial_gui_name;
use pipette_keyboard_data::{KeyboardData, MacroAction};
use pipette_keycodes::{CustomKeycode, KeyboardContext, KeycodeTable};

pub fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    pipette_js_json::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

pub fn at<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.as_object().and_then(|o| o.get(key)).unwrap_or_else(|| panic!("no {key}"))
}

pub fn has<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object().and_then(|o| o.get(key))
}

pub fn list(value: &Value) -> &[Value] {
    match value {
        Value::Array(items) => items,
        other => panic!("not a list: {other:?}"),
    }
}

pub fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.to_string_lossy().into_owned(),
        other => panic!("not a string: {other:?}"),
    }
}

pub fn number(value: &Value) -> f64 {
    match value {
        Value::Number(n) => *n,
        other => panic!("not a number: {other:?}"),
    }
}

pub fn flag(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        other => panic!("not a boolean: {other:?}"),
    }
}

pub fn json(value: &Value) -> String {
    pipette_js_json::stringify(value)
}

pub fn js_text(s: &str) -> Value {
    Value::String(s.into())
}

pub fn numbers(values: &[f64]) -> Value {
    Value::Array(values.iter().map(|&n| Value::Number(n)).collect())
}

pub fn object(properties: Vec<(&str, Value)>) -> Value {
    Value::Object(properties.into_iter().collect::<Object>())
}

/// The keycodes of the recording script's keyboard.
pub fn keyboard_table(protocol: i32, definition: &Value, layers: u32) -> KeycodeTable {
    let custom = list(at(definition, "customKeycodes"))
        .iter()
        .map(|c| CustomKeycode {
            name: has(c, "name").map(text),
            title: has(c, "title").map(text),
            short_name: has(c, "shortName").map(text),
        })
        .collect();
    let mut features: HashSet<String> = ["caps_word", "layer_lock", "repeat_key"].map(str::to_owned).into();
    if protocol >= 5 {
        features.insert("persistent_default_layer".to_owned());
    }
    KeycodeTable::for_keyboard(&KeyboardContext {
        vial_protocol: protocol,
        layers,
        macro_count: 16,
        tap_dance_count: 32,
        custom_keycodes: Some(custom),
        midi: String::new(),
        supported_features: features,
    })
    .unwrap()
}

pub fn macro_action(value: &Value) -> MacroAction {
    let keycodes = || list(at(value, "keycodes")).iter().map(|k| number(k) as i64).collect();
    match text(at(value, "type")).as_str() {
        "text" => match at(value, "text") {
            Value::String(s) => MacroAction::Text(s.clone()),
            other => panic!("not a string: {other:?}"),
        },
        "tap" => MacroAction::Tap(keycodes()),
        "down" => MacroAction::Down(keycodes()),
        "up" => MacroAction::Up(keycodes()),
        "delay" => MacroAction::Delay(number(at(value, "delay"))),
        other => panic!("action {other}"),
    }
}

pub fn macro_list(value: &Value) -> Vec<Vec<MacroAction>> {
    list(value).iter().map(|m| list(m).iter().map(macro_action).collect()).collect()
}

pub fn action_value(action: &MacroAction) -> Value {
    let kind = ("type", js_text(action.tag()));
    let rest = match action {
        MacroAction::Text(s) => ("text", Value::String(s.clone())),
        MacroAction::Delay(d) => ("delay", Value::Number(*d)),
        MacroAction::Tap(k) | MacroAction::Down(k) | MacroAction::Up(k) => {
            ("keycodes", Value::Array(k.iter().map(|&k| Value::Number(k as f64)).collect()))
        }
    };
    object(vec![kind, rest])
}

pub fn actions_value(actions: &[MacroAction]) -> Value {
    Value::Array(actions.iter().map(action_value).collect())
}

pub fn macros_value(macros: &[Vec<MacroAction>]) -> Value {
    Value::Array(macros.iter().map(|m| actions_value(m)).collect())
}

fn record(value: &Value) -> Object {
    value.as_object().unwrap().clone()
}

/// The state of a fixture's `state` object.
pub fn state_from(value: &Value) -> KeyboardData {
    let n = |key: &str| number(at(value, key));
    let names = list(at(value, "layerNames"))
        .iter()
        .map(|v| match v {
            Value::String(s) => s.clone(),
            other => panic!("not a string: {other:?}"),
        })
        .collect::<Vec<JsString>>();
    KeyboardData {
        is_dummy: flag(at(value, "isDummy")),
        via_protocol: n("viaProtocol"),
        vial_protocol: n("vialProtocol"),
        uid: text(at(value, "uid")).into(),
        definition: match at(value, "definition") {
            Value::Null => None,
            definition => Some(definition.clone()),
        },
        layers: n("layers") as u32,
        rows: n("rows"),
        cols: n("cols"),
        keymap: record(at(value, "keymap")),
        encoder_layout: record(at(value, "encoderLayout")),
        encoder_count: n("encoderCount") as u32,
        layout_options: n("layoutOptions"),
        macro_count: n("macroCount") as usize,
        macro_buffer_size: n("macroBufferSize") as usize,
        macro_buffer: list(at(value, "macroBuffer")).iter().map(number).collect(),
        parsed_macros: match at(value, "parsedMacros") {
            Value::Null => None,
            macros => Some(macro_list(macros)),
        },
        tap_dance_entries: list(at(value, "tapDanceEntries")).to_vec(),
        combo_entries: list(at(value, "comboEntries")).to_vec(),
        key_override_entries: list(at(value, "keyOverrideEntries")).to_vec(),
        alt_repeat_key_entries: list(at(value, "altRepeatKeyEntries")).to_vec(),
        feature_flags: n("featureFlags"),
        supported_qsids: list(at(value, "supportedQsids")).iter().map(number).collect(),
        qmk_settings_values: record(at(value, "qmkSettingsValues")),
        layer_names: names,
        unlocked: Some(flag(at(value, "unlocked"))),
    }
}

/// A state as the fixtures write it.
pub fn state_value(state: &KeyboardData) -> Value {
    let n = Value::Number;
    let items = |v: &[Value]| Value::Array(v.to_vec());
    object(vec![
        ("isDummy", Value::Bool(state.is_dummy)),
        ("viaProtocol", n(state.via_protocol)),
        ("vialProtocol", n(state.vial_protocol)),
        ("uid", Value::String(state.uid.clone())),
        ("definition", state.definition.clone().unwrap_or(Value::Null)),
        ("layers", n(f64::from(state.layers))),
        ("rows", n(state.rows)),
        ("cols", n(state.cols)),
        ("keymap", Value::Object(state.keymap.clone())),
        ("encoderLayout", Value::Object(state.encoder_layout.clone())),
        ("encoderCount", n(f64::from(state.encoder_count))),
        ("layoutOptions", n(state.layout_options)),
        ("macroCount", n(state.macro_count as f64)),
        ("macroBufferSize", n(state.macro_buffer_size as f64)),
        ("macroBuffer", numbers(&state.macro_buffer)),
        ("parsedMacros", state.parsed_macros.as_deref().map_or(Value::Null, macros_value)),
        ("tapDanceEntries", items(&state.tap_dance_entries)),
        ("comboEntries", items(&state.combo_entries)),
        ("keyOverrideEntries", items(&state.key_override_entries)),
        ("altRepeatKeyEntries", items(&state.alt_repeat_key_entries)),
        ("featureFlags", n(state.feature_flags)),
        ("supportedQsids", numbers(&state.supported_qsids)),
        ("qmkSettingsValues", Value::Object(state.qmk_settings_values.clone())),
        ("layerNames", Value::Array(state.layer_names.iter().map(|s| Value::String(s.clone())).collect())),
        ("unlocked", Value::Bool(state.unlocked == Some(true))),
    ])
}

/// Fails on the first property that differs, without printing whole states.
pub fn assert_same(actual: &Value, expected: &Value, context: &str) {
    if json(actual) == json(expected) {
        return;
    }
    match (actual, expected) {
        (Value::Object(a), Value::Object(e)) => {
            let keys = |o: &Object| o.keys().map(|k| k.to_string_lossy().into_owned()).collect::<Vec<_>>();
            assert_eq!(keys(a), keys(e), "{context}: properties");
            for (key, value) in e.iter() {
                let key = key.to_string_lossy();
                assert_same(a.get(&key).unwrap(), value, &format!("{context}.{key}"));
            }
        }
        (Value::Array(a), Value::Array(e)) => {
            assert_eq!(a.len(), e.len(), "{context}: length");
            for (i, (a, e)) in a.iter().zip(e).enumerate() {
                assert_same(a, e, &format!("{context}[{i}]"));
            }
        }
        _ => panic!("{context}: {} != {}", json(actual), json(expected)),
    }
}

/// Fails with the surroundings of the first difference of two texts.
pub fn assert_text(actual: &str, expected: &str, context: &str) {
    if actual == expected {
        return;
    }
    let at = actual.bytes().zip(expected.bytes()).position(|(a, e)| a != e);
    let at = at.unwrap_or_else(|| actual.len().min(expected.len()));
    let around = |s: &str| {
        let from =
            (0..=at.saturating_sub(80).min(s.len())).rev().find(|&i| s.is_char_boundary(i)).unwrap_or(0);
        let to = ((at + 80).min(s.len())..=s.len()).find(|&i| s.is_char_boundary(i)).unwrap_or(s.len());
        s[from..to].to_owned()
    };
    panic!("{context}: byte {at}: {:?} != {:?}", around(actual), around(expected));
}

// --- Stated differences from the recordings ---

/// A `.vil` text of the TypeScript as this build writes it: a name vial-gui
/// does not read back is written in hexadecimal, where the TypeScript writes
/// the name and vial-gui reads KC_NO.
pub fn with_vial_gui_names(recorded: &str, table: &KeycodeTable) -> String {
    let hex: std::collections::HashMap<String, String> = (0..=0xffff)
        .map(|code| (table.serialize(code), vial_gui_name(code, table)))
        .filter(|(name, written)| name != written)
        .collect();
    let mut out = String::new();
    // The texts between quotes; a quote behind a backslash is not one.
    let (mut from, mut open, mut escaped) = (0, None, false);
    for (at, c) in recorded.char_indices() {
        match (c, open) {
            _ if escaped => escaped = false,
            ('\\', Some(_)) => escaped = true,
            ('"', None) => open = Some(at + 1),
            ('"', Some(start)) => {
                if let Some(written) = hex.get(&recorded[start..at]) {
                    out.push_str(&recorded[from..start]);
                    out.push_str(written);
                    from = at;
                }
                open = None;
            }
            _ => {}
        }
    }
    out.push_str(&recorded[from..]);
    out
}

/// The `qmkSettings` of a vial-gui file as this build reads them: every value
/// has the bytes of its setting, where the TypeScript drops the zeros above
/// the last bit set and writes fewer bytes than the setting has.
pub fn with_padded_settings(file: &Value) -> Value {
    let mut file = file.as_object().unwrap().clone();
    let settings = file.get("qmkSettings").and_then(Value::as_object).cloned().unwrap_or_default();
    let padded = settings.iter().map(|(qsid, value)| {
        let mut bytes = list(value).to_vec();
        if !bytes.is_empty() {
            let id: f64 = qsid.to_string_lossy().parse().unwrap_or(f64::NAN);
            let width = pipette_vial::qmk_setting_width(id as u16);
            bytes.resize(bytes.len().max(width), Value::Number(0.0));
        }
        (qsid.clone(), Value::Array(bytes))
    });
    file.insert("qmkSettings", Value::Object(padded.collect()));
    Value::Object(file)
}

/// A `.vil` text of the TypeScript as this build writes it: a 4-byte setting
/// with its top bit set is written unsigned, where the TypeScript writes the
/// negative number, which vial-gui cannot send and the TypeScript reads as
/// nothing.
pub fn with_unsigned_settings(recorded: &str) -> String {
    let Some(at) = recorded.find("\"settings\": {") else { return recorded.to_owned() };
    let (before, settings) = recorded.split_at(at);
    let lines = settings.split('\n').map(|line| {
        let Some((key, value)) = line.split_once(": -") else { return line.to_owned() };
        let comma = if value.ends_with(',') { "," } else { "" };
        let value: u32 = value.trim_end_matches(',').parse().unwrap();
        format!("{key}: {}{comma}", value.wrapping_neg())
    });
    format!("{before}{}", lines.collect::<Vec<_>>().join("\n"))
}
