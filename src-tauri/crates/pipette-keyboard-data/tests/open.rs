// SPDX-License-Identifier: GPL-2.0-or-later
// Opening files on a keyboard of each protocol, those made on the other one
// included: what is read, what is written to the keyboard and what the state
// is after, and the refusal of broken files.
//
// The recordings are what the TypeScript does. Where this build differs on
// purpose, the difference is stated here:
//
// - The state starts from the keyboard's and takes from the file only what the
//   keyboard has. The TypeScript replaces whole parts of the state with the
//   file's.
// - A place listed in `stated_skips` is not written; the TypeScript writes it.
// - -1 and a vial-gui file without `layout_options` mean the file does not say,
//   where the TypeScript writes 0xffff or 0.
// - The macro buffer written is the whole buffer, the file's macros first and
//   empty ones after them; the TypeScript writes the file's numbers. A buffer
//   without its final 0 leaves the macros out; the TypeScript writes it.
// - A negative 4-byte setting of a `.vil` file is the value of its bits; the
//   TypeScript reads it as nothing.
// - A rollback writes back only the places written (tested against the virtual
//   keyboard in device.rs); the TypeScript writes its whole state.
// - `guiWideMacro` is read, its macro left out; the TypeScript refuses it.

#![allow(clippy::unwrap_used)]

mod common;
#[path = "common/recorder.rs"]
mod recorder;

use std::collections::HashMap;

use common::*;
use pipette_js_json::Value;
use pipette_keyboard_data::macros::split_macro_buffer;
use pipette_keyboard_data::vil_compat::uid_differs;
use pipette_keyboard_data::{
    ApplyPlan, DeviceWrite, KeyboardData, LayoutFile, Place, SkipReason, VilFile, load_pipette_file,
    needs_unlock, plan_apply_vil_file, read_layout_file,
};
use pipette_keycodes::KeycodeTable;
use recorder::packets;

/// The value the recording wrote once, at this place.
fn resolve<'a>(pool: &'a [Value], place: &Value) -> &'a Value {
    &pool[number(place) as usize]
}

/// A state whose properties are places in the pool.
fn resolve_state(pool: &[Value], places: &Value) -> Value {
    let places = places.as_object().unwrap();
    let state = places.iter().map(|(key, place)| (key.clone(), resolve(pool, place).clone()));
    Value::Object(state.collect())
}

/// The place a recorded call writes, and whether it is one the file does not
/// name: it writes -1, or its position is no number (`null` as recorded), where
/// the TypeScript writes position 0.
fn place_of(call: &Value) -> (Place, bool) {
    let args = list(at(call, "args"));
    let n = |i: usize| number(&args[i]) as u32;
    let nameless = matches!(text(at(call, "method")).as_str(), "setKeycode" | "setEncoder")
        && args[..3].contains(&Value::Null);
    if nameless {
        return (Place::LayoutOptions, true);
    }
    let index = |i: usize| number(&args[i]) as usize;
    let absent = |i: usize| args[i] == Value::Number(-1.0);
    match text(at(call, "method")).as_str() {
        "setKeycode" => (Place::Key { layer: n(0), row: n(1), col: n(2) }, absent(3)),
        "setEncoder" => (Place::Encoder { layer: n(0), index: n(1), direction: n(2) }, absent(3)),
        "setMacroBuffer" => (Place::MacroBuffer, false),
        "setLayoutOptions" => (Place::LayoutOptions, false),
        "setTapDance" => (Place::TapDance { index: index(0) }, false),
        "setCombo" => (Place::Combo { index: index(0) }, false),
        "setKeyOverride" => (Place::KeyOverride { index: index(0) }, false),
        "setAltRepeatKey" => (Place::AltRepeatKey { index: index(0) }, false),
        "qmkSettingsSet" => (Place::QmkSetting { qsid: number(&args[0]) as u16 }, false),
        other => panic!("{other}"),
    }
}

/// The settings a vial-gui file holds as negative numbers, with the bytes of
/// their bits.
fn negative_settings(source: &str) -> Vec<(u16, Vec<u8>)> {
    let Ok(file) = pipette_js_json::parse(source) else { return Vec::new() };
    let settings = has(&file, "settings").and_then(Value::as_object).cloned().unwrap_or_default();
    settings
        .iter()
        .filter_map(|(qsid, value)| match value {
            Value::Number(n) if *n < 0.0 && has(&file, "layout").is_some() => {
                let bytes = (*n as i32).to_le_bytes().to_vec();
                Some((qsid.to_string_lossy().parse().unwrap(), bytes))
            }
            _ => None,
        })
        .collect()
}

/// The reports of the recorded calls this build makes too.
fn recorded_packets(calls: &[Value], left_out: &[Place], negative: &[(u16, Vec<u8>)]) -> Vec<String> {
    calls
        .iter()
        .filter(|call| {
            let (place, absent) = place_of(call);
            !absent && place != Place::MacroBuffer && !left_out.contains(&place)
        })
        .flat_map(|call| {
            let own = negative.iter().find(|(qsid, _)| place_of(call).0 == Place::QmkSetting { qsid: *qsid });
            match own {
                Some((qsid, data)) => packets(&[DeviceWrite::QmkSetting { qsid: *qsid, data: data.clone() }]),
                None => list(at(call, "packets")).iter().map(text).collect(),
            }
        })
        .collect()
}

fn macro_bytes(writes: &[DeviceWrite]) -> Option<&Vec<u8>> {
    writes.iter().find_map(|w| match w {
        DeviceWrite::MacroBuffer(bytes) => Some(bytes),
        _ => None,
    })
}

/// The whole buffer for the numbers the TypeScript writes: its macros, the
/// keyboard's own where one is left out, then zeros.
fn whole_buffer(recorded: &[f64], current: &KeyboardData, left_out: &[Place]) -> Vec<u8> {
    let own = split_macro_buffer(&current.macro_buffer, current.macro_count);
    let mut macros = split_macro_buffer(recorded, current.macro_count);
    macros.resize(current.macro_count, Vec::new());
    for place in left_out {
        if let Place::Macro { index } = *place
            && index < macros.len()
        {
            macros[index] = own.get(index).cloned().unwrap_or_default();
        }
    }
    let used = macros.iter().rposition(|m| !m.is_empty()).map_or(0, |last| last + 1);
    let mut buffer: Vec<u8> = Vec::new();
    for m in &macros[..used] {
        buffer.extend(m.iter().map(|&b| b as u8));
        buffer.push(0);
    }
    assert!(buffer.len() <= current.macro_buffer_size);
    buffer.resize(current.macro_buffer_size, 0);
    buffer
}

/// The state of the TypeScript taken over `current`, without what is left out.
fn merged(current: &KeyboardData, theirs: &Value, left_out: &[Place], plan: &ApplyPlan) -> Value {
    let mut state = state_value(current).as_object().unwrap().clone();
    let dummy = current.is_dummy;
    for (key, place) in [("keymap", 0), ("encoderLayout", 1)] {
        let mut record = at(&Value::Object(state.clone()), key).as_object().unwrap().clone();
        for (position, value) in at(theirs, key).as_object().unwrap().iter() {
            let position = position.to_string_lossy().into_owned();
            let p: Vec<u32> = position.split(',').map(|n| n.parse().unwrap_or(u32::MAX)).collect();
            let at_place = match (p.as_slice(), place) {
                ([layer, row, col], 0) => Place::Key { layer: *layer, row: *row, col: *col },
                ([layer, index, direction], 1) => {
                    Place::Encoder { layer: *layer, index: *index, direction: *direction }
                }
                _ => continue,
            };
            let has = record.contains_key(&position);
            if has && !left_out.contains(&at_place) && *value != Value::Number(-1.0) {
                record.insert(position.as_str(), value.clone());
            }
        }
        state.insert(key, Value::Object(record));
    }
    type MakePlace = fn(usize) -> Place;
    let lists: [(&str, MakePlace); 4] = [
        ("tapDanceEntries", |index| Place::TapDance { index }),
        ("comboEntries", |index| Place::Combo { index }),
        ("keyOverrideEntries", |index| Place::KeyOverride { index }),
        ("altRepeatKeyEntries", |index| Place::AltRepeatKey { index }),
    ];
    for (key, place) in lists {
        let mut items = list(at(&Value::Object(state.clone()), key)).to_vec();
        for (i, value) in list(at(theirs, key)).iter().enumerate() {
            if left_out.contains(&place(i)) {
                continue;
            }
            match items.get_mut(i) {
                Some(item) => *item = value.clone(),
                None if dummy => items.push(value.clone()),
                None => {}
            }
        }
        state.insert(key, Value::Array(items));
    }
    let mut settings = current.qmk_settings_values.clone();
    for (qsid, value) in at(theirs, "qmkSettingsValues").as_object().unwrap().iter() {
        let qsid = qsid.to_string_lossy().into_owned();
        let place = Place::QmkSetting { qsid: qsid.parse().unwrap_or(0) };
        if (dummy || settings.contains_key(&qsid)) && !left_out.contains(&place) {
            settings.insert(qsid.as_str(), value.clone());
        }
    }
    state.insert("qmkSettingsValues", Value::Object(settings));
    if !left_out.contains(&Place::LayoutOptions) {
        state.insert("layoutOptions", at(theirs, "layoutOptions").clone());
    }
    state.insert("layerNames", at(theirs, "layerNames").clone());
    if let Some(bytes) = macro_bytes(&plan.writes) {
        state.insert("macroBuffer", numbers(&bytes.iter().map(|&b| f64::from(b)).collect::<Vec<_>>()));
        state.insert("parsedMacros", Value::Null);
    } else if dummy && !plan.state.macro_buffer.eq(&current.macro_buffer) {
        state.insert("macroBuffer", at(theirs, "macroBuffer").clone());
        state.insert("parsedMacros", at(theirs, "parsedMacros").clone());
    }
    Value::Object(state)
}

/// `value` with the bytes of `negative` in its settings property `key`.
fn with_settings(value: Value, key: &str, negative: &[(u16, Vec<u8>)]) -> Value {
    let mut settings = at(&value, key).as_object().unwrap().clone();
    for (qsid, bytes) in negative {
        let bytes: Vec<f64> = bytes.iter().map(|&b| f64::from(b)).collect();
        settings.insert(qsid.to_string(), numbers(&bytes));
    }
    let mut whole = value.as_object().unwrap().clone();
    whole.insert(key, Value::Object(settings));
    Value::Object(whole)
}

struct Checked {
    skipped: Vec<(Place, SkipReason)>,
}

/// Compares a plan with the recorded apply.
fn check_apply(
    source: &LayoutFile,
    current: &KeyboardData,
    table: &KeycodeTable,
    pool: &[Value],
    recorded: &Value,
    context: &str,
    // For a vial-gui file, the settings it holds as negative numbers.
    vial_gui: Option<&[(u16, Vec<u8>)]>,
) -> Checked {
    let negative = vial_gui.unwrap_or_default();
    let result = at(recorded, "result");
    let calls: Vec<Value> = list(at(recorded, "calls")).iter().map(|c| resolve(pool, c).clone()).collect();
    assert_eq!(needs_unlock(current), flag(at(recorded, "needsUnlock")), "{context}: unlock");
    let plan = match plan_apply_vil_file(source, current, table) {
        Ok(plan) => plan,
        Err(error) => {
            assert!(has(result, "error").is_some(), "{context}: {error}");
            assert!(calls.is_empty(), "{context}");
            return Checked { skipped: Vec::new() };
        }
    };
    let ok = at(result, "ok");
    let mut left_out: Vec<Place> = plan.skipped.iter().map(|s| s.place.clone()).collect();
    left_out.extend(source.unmentioned.iter().cloned());

    let file = &source.file;
    let protocol = file.vial_protocol().filter(|p| p.fract() == 0.0 && (0.0..=6.0).contains(p));
    assert_eq!(plan.unknown_protocol, protocol.is_none(), "{context}: protocol");
    let other = uid_differs(&file.uid(), &current.uid.to_string_lossy()).unwrap_or(true);
    assert_eq!(plan.other_keyboard, other, "{context}: uid");
    let named = file.layer_names().is_some_and(|n| !n.is_empty());
    assert_eq!(plan.layer_names.is_some(), named, "{context}: layer names");
    assert_eq!(plan.writes.len(), plan.rollback.len(), "{context}");

    if !flag(at(ok, "ok")) {
        // The TypeScript stopped at the failed call.
        let failed = calls.iter().position(|c| has(c, "failed").is_some()).unwrap();
        let sent = recorded_packets(&calls[..failed], &left_out, negative);
        assert_eq!(packets(&plan.writes)[..sent.len()], sent, "{context}: writes");
    } else {
        assert_eq!(packets(&plan.writes), recorded_packets(&calls, &left_out, negative), "{context}: writes");
        let macros = calls.iter().find(|c| place_of(c).0 == Place::MacroBuffer);
        if left_out.contains(&Place::MacroBuffer) {
            assert_eq!(macro_bytes(&plan.writes), None, "{context}: macros");
        } else if let Some(call) = macros {
            let numbers: Vec<f64> = list(&list(at(call, "args"))[0]).iter().map(number).collect();
            let expected = whole_buffer(&numbers, current, &left_out);
            assert_eq!(macro_bytes(&plan.writes), Some(&expected), "{context}: macros");
        }
        let mut theirs = resolve_state(pool, at(recorded, "state"));
        if vial_gui.is_some() {
            // Stated difference: vial-gui's settings keep their width.
            let settings = object(vec![("qmkSettings", at(&theirs, "qmkSettingsValues").clone())]);
            let padded = at(&with_padded_settings(&settings), "qmkSettings").clone();
            let mut whole = theirs.as_object().unwrap().clone();
            whole.insert("qmkSettingsValues", padded);
            theirs = Value::Object(whole);
        }
        if !negative.is_empty() {
            theirs = with_settings(theirs, "qmkSettingsValues", negative);
        }
        let expected = merged(current, &theirs, &left_out, &plan);
        assert_same(&state_value(&plan.state), &expected, context);
    }
    Checked { skipped: plan.skipped.into_iter().map(|s| (s.place, s.reason)).collect() }
}

#[test]
fn files_are_read_applied_and_opened_as_recorded() {
    let made: HashMap<String, Value> =
        ["5", "6"].map(|p| (p.to_owned(), fixture(&format!("files-{p}.json")))).into();
    for protocol in [5, 6] {
        let recorded = fixture(&format!("open-{protocol}.json"));
        let current = state_from(at(&recorded, "current"));
        let table = keyboard_table(protocol, current.definition.as_ref().unwrap(), current.layers);
        let pool = list(at(&recorded, "pool"));
        let mut opened = 0;
        let mut applied = 0;
        let mut skips = Vec::new();
        for case in list(at(&recorded, "cases")) {
            let file_name = text(at(case, "name"));
            let name = format!("{file_name} on {protocol}");
            let source = has(case, "text").map(text).unwrap_or_else(|| {
                let states = list(at(&made[&text(at(case, "from"))], "states"));
                let state = text(at(case, "state"));
                let state = states.iter().find(|s| text(at(s, "name")) == state).unwrap();
                text(at(state, &text(at(case, "field"))))
            });
            let vial_gui = pipette_js_json::parse(&source).is_ok_and(|v| has(&v, "layout").is_some());

            let read = read_layout_file(&source, Some(protocol), &table);
            match at(case, "loaded") {
                Value::Null if file_name == "guiWideMacro" => assert!(read.is_ok(), "{name}"),
                Value::Null => assert!(read.is_err(), "{name}: read"),
                expected => {
                    let read = read.unwrap_or_else(|e| panic!("{name}: {e}"));
                    let expected = pipette_js_json::parse(&text(expected)).unwrap();
                    // Stated difference: vial-gui's settings keep their width.
                    let expected = if vial_gui { with_padded_settings(&expected) } else { expected };
                    let negative = negative_settings(&source);
                    let expected = with_settings(expected, "qmkSettings", &negative);
                    assert_text(&json(&read.file.to_value()), &json(&expected), &name);
                    let checked = check_apply(
                        &read,
                        &current,
                        &table,
                        pool,
                        at(case, "apply"),
                        &name,
                        vial_gui.then_some(&negative[..]),
                    );
                    skips.extend(checked.skipped.into_iter().map(|s| (file_name.clone(), s.0, s.1)));
                    applied += 1;
                }
            }

            let Some(expected) = has(case, "opened") else { continue };
            let file = VilFile::parse(&source).ok().filter(|vil| !vil.is_v1());
            let loaded = file.map(|vil| load_pipette_file(&vil));
            match has(expected, "ok") {
                None => assert!(!matches!(loaded, Some(Ok(_))), "{name}: opened"),
                Some(expected) => {
                    let loaded = loaded.unwrap_or_else(|| panic!("{name}: refused"));
                    let loaded = loaded.unwrap_or_else(|e| panic!("{name}: {e}"));
                    let state = resolve_state(pool, at(expected, "state"));
                    assert_same(&state_value(&loaded.data), &state, &name);
                    let pipette = loaded.data.serialize(&loaded.table).to_json_pretty();
                    assert_text(&pipette, &text(resolve(pool, at(expected, "pipette"))), &name);
                    opened += 1;
                }
            }
        }
        assert!(applied > 30 && opened > 15, "{applied} applied, {opened} opened");
        let expected = stated_skips(protocol);
        for skip in &skips {
            if !expected.contains(skip) {
                println!("not stated on {protocol}: {skip:?}");
            }
        }
        assert_eq!(skips.len(), expected.len(), "on {protocol}");
        assert!(expected.iter().all(|s| skips.contains(s)), "on {protocol}");

        for case in list(at(&recorded, "applied")) {
            let name = format!("{} on {protocol}", text(at(case, "name")));
            let current = state_from(at(case, "current"));
            let vil = VilFile::parse(&text(at(case, "vil"))).unwrap();
            check_apply(&vil.into(), &current, &table, pool, at(case, "apply"), &name, None);
        }
    }
}

/// Every place left out of an apply, by file.
fn stated_skips(protocol: i32) -> Vec<(String, Place, SkipReason)> {
    use SkipReason::{InvalidValue, Macro, NoSuchKeycode, NotOnKeyboard, Unterminated};
    let mut skips: Vec<(&str, Place, SkipReason)> = Vec::new();
    let key = |layer, row, col| Place::Key { layer, row, col };
    let macros = |index| Place::Macro { index };
    for name in ["rich-5", "rich-6", "parsed-5", "parsed-6"] {
        let (pipette, vil) = (format!("{name}.pipette"), format!("{name}.vil"));
        let (pipette, vil): (&str, &str) = (pipette.leak(), vil.leak());
        // Text outside ASCII that only the editor's macros hold.
        if name.starts_with("parsed") {
            skips.push((vil, macros(0), Macro));
        }
        if protocol == 5 {
            // PDF(1) and SH_T(KC_A) have no number in protocol 5; a protocol
            // 6 file converted to 5 keeps SH_T's.
            skips.push((vil, key(1, 1, 3), NoSuchKeycode));
            skips.push((vil, key(1, 1, 6), NoSuchKeycode));
            skips.push((pipette, key(1, 1, 6), NoSuchKeycode));
            if name.ends_with('5') {
                skips.push((pipette, key(1, 1, 3), NoSuchKeycode));
            }
        }
    }
    // Macros with bytes outside ASCII, when the file is read by name or
    // converted to the other protocol.
    for name in ["full-5.vil", "full-6.vil"] {
        skips.extend([(name, macros(0), Macro), (name, macros(3), Macro)]);
    }
    if protocol == 5 {
        skips.extend([("full-6.pipette", macros(0), Macro), ("full-6.pipette", macros(3), Macro)]);
    } else {
        // Macro 1 has a number that is no key of protocol 6.
        skips.extend([0, 1, 3].map(|i| ("full-5.pipette", macros(i), Macro)));
    }
    // The buffer of the full files has no final 0 on the protocol they were
    // made on.
    let own = if protocol == 5 { "full-5.pipette" } else { "full-6.pipette" };
    skips.push((own, Place::MacroBuffer, Unterminated));
    // The virtual keyboard has no encoder.
    for name in ["encoder-5.pipette", "encoder-5.vil", "encoder-6.pipette", "encoder-6.vil"] {
        for layer in 0..2 {
            for (index, direction) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                skips.push((name, Place::Encoder { layer, index, direction }, NotOnKeyboard));
            }
        }
    }
    let encoder = |direction| Place::Encoder { layer: 0, index: 0, direction };
    let file_key = |key: &str| Place::FileKey { key: key.to_owned() };
    skips.extend([
        ("layers33", key(32, 0, 0), NotOnKeyboard),
        ("layersOdd", file_key("x,0,0"), NotOnKeyboard),
        ("layersOdd", file_key(" 2abc,0,0"), NotOnKeyboard),
        ("keymapArray", file_key("0"), NotOnKeyboard),
        ("keymapArray", file_key("1"), NotOnKeyboard),
        ("qmkNotArray", Place::QmkSetting { qsid: 1 }, InvalidValue),
        ("encoderMinusOne", encoder(1), NotOnKeyboard),
        ("v5StandIns", encoder(0), NotOnKeyboard),
        ("v5StandIns", encoder(1), NotOnKeyboard),
        ("guiPlain", macros(1), Macro),
    ]);
    if protocol == 5 {
        skips.push(("v5StandIns", key(0, 0, 0), NoSuchKeycode));
        skips.push(("v5StandIns", Place::TapDance { index: 0 }, NoSuchKeycode));
    }
    let mut skips: Vec<(String, Place, SkipReason)> =
        skips.into_iter().map(|(name, place, reason)| (name.to_owned(), place, reason)).collect();
    // bento-max.vil is of a larger keyboard with more custom keycodes: its
    // USER07, USER08 and USER13 are unknown, and the rest of it beyond the
    // virtual keyboard's 4 layers of 5 by 14.
    skips.extend(bento_skips());
    skips
}

fn bento_skips() -> Vec<(String, Place, SkipReason)> {
    let data = pipette_js_json::parse(&text(at(&fixture("pure.json"), "bento"))).unwrap();
    let mut skips = Vec::new();
    let mut skip = |place, reason| skips.push(("bento".to_owned(), place, reason));
    for (layer, rows) in list(at(&data, "layout")).iter().enumerate() {
        for (row, cols) in list(rows).iter().enumerate() {
            for (col, value) in list(cols).iter().enumerate() {
                let place = Place::Key { layer: layer as u32, row: row as u32, col: col as u32 };
                let unknown = ["USER07", "USER08", "USER13"].iter().any(|n| *value == js_text(n));
                if unknown {
                    skip(place, SkipReason::NoSuchKeycode);
                } else if *value != Value::Number(-1.0) && (layer >= 4 || row >= 5 || col >= 14) {
                    skip(place, SkipReason::NotOnKeyboard);
                }
            }
        }
    }
    for (layer, encoders) in list(at(&data, "encoder_layout")).iter().enumerate() {
        for (index, pair) in list(encoders).iter().enumerate() {
            for (direction, value) in list(pair).iter().enumerate() {
                if *value != Value::Number(-1.0) {
                    let (layer, index) = (layer as u32, index as u32);
                    let place = Place::Encoder { layer, index, direction: direction as u32 };
                    skip(place, SkipReason::NotOnKeyboard);
                }
            }
        }
    }
    skips
}
