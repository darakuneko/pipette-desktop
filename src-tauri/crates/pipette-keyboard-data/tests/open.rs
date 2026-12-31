// SPDX-License-Identifier: GPL-2.0-or-later
// Opening files on a keyboard of each protocol, those made on the other one
// included: what is read, what is written to the keyboard and what the state
// is after, and the refusal of broken files.
//
// The recordings are what the TypeScript does. Where this build differs on
// purpose, the difference is stated here:
//
// - A place listed in `stated_skips` is left out and reported. The TypeScript
//   writes KC_NO or the number as it is there, or writes nothing and says
//   nothing.
// - Layout options of -1, and a vial-gui file without `layout_options`, mean
//   the file does not say; the TypeScript writes 0xffff or 0.
// - A macro buffer that is full without its final 0 leaves the macros out; the
//   TypeScript refuses the file.
// - A QMK setting that is no list of bytes is left out; the TypeScript gives up
//   on the file.
// - A rollback writes back only the places written (tested against the virtual
//   keyboard in device.rs); the TypeScript writes its whole state.
// - `guiWideMacro` is read, its macro left out; the TypeScript refuses it.
// - The macros of a `.pipette` file written without the text they cannot type
//   are named for a confirmation; the TypeScript asks for a vial-gui file only.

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
    ApplyPlan, DeviceWrite, KeyboardData, LayoutFile, Place, SkipReason, Skipped, VilFile, load_pipette_file,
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

/// The place a recorded call writes.
fn place_of(call: &Value) -> Place {
    let args = list(at(call, "args"));
    let n = |i: usize| number(&args[i]) as u32;
    let index = |i: usize| number(&args[i]) as usize;
    match text(at(call, "method")).as_str() {
        "setKeycode" => Place::Key { layer: n(0), row: n(1), col: n(2) },
        "setEncoder" => Place::Encoder { layer: n(0), index: n(1), direction: n(2) },
        "setMacroBuffer" => Place::MacroBuffer,
        "setLayoutOptions" => Place::LayoutOptions,
        "setTapDance" => Place::TapDance { index: index(0) },
        "setCombo" => Place::Combo { index: index(0) },
        "setKeyOverride" => Place::KeyOverride { index: index(0) },
        "setAltRepeatKey" => Place::AltRepeatKey { index: index(0) },
        "qmkSettingsSet" => Place::QmkSetting { qsid: number(&args[0]) as u16 },
        other => panic!("{other}"),
    }
}

/// The reports of the recorded calls this build makes too.
fn recorded_packets(calls: &[Value], left_out: &[Place]) -> Vec<String> {
    calls
        .iter()
        .filter(|call| {
            let place = place_of(call);
            place != Place::MacroBuffer && !left_out.contains(&place)
        })
        .flat_map(|call| list(at(call, "packets")).iter().map(text))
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

/// Whether the TypeScript refused the file for the size of its macros.
fn too_large(result: &Value) -> bool {
    has(result, "ok").and_then(|ok| has(ok, "reason")).is_some_and(|r| *r == js_text("macrosTooLarge"))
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
) -> Checked {
    let result = at(recorded, "result");
    let calls: Vec<Value> = list(at(recorded, "calls")).iter().map(|c| resolve(pool, c).clone()).collect();
    assert_eq!(needs_unlock(current), flag(at(recorded, "needsUnlock")), "{context}: unlock");
    let plan = match plan_apply_vil_file(source, current, table) {
        Ok(plan) => plan,
        Err(error) => {
            assert!(has(result, "error").is_some() || too_large(result), "{context}: {error}");
            assert!(calls.is_empty(), "{context}");
            return Checked { skipped: Vec::new() };
        }
    };
    if has(result, "error").is_some() {
        // The TypeScript gives up on a QMK setting that is no list of bytes;
        // here only that setting stays as it is.
        assert!(context.starts_with("qmkNotArray "), "{context}");
        let skipped = plan.skipped.into_iter().map(|s| (s.place, s.reason)).collect();
        return Checked { skipped };
    }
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

    if too_large(result) {
        // The TypeScript refuses a buffer that is full without a final 0;
        // here only the macros stay as they are.
        assert!(calls.is_empty(), "{context}");
        let unterminated = Skipped::new(Place::MacroBuffer, SkipReason::Unterminated);
        assert!(plan.skipped.contains(&unterminated), "{context}: {:?}", plan.skipped);
    } else if !flag(at(ok, "ok")) {
        // The TypeScript stopped at the failed call.
        let failed = calls.iter().position(|c| has(c, "failed").is_some()).unwrap();
        let sent = recorded_packets(&calls[..failed], &left_out);
        assert_eq!(packets(&plan.writes)[..sent.len()], sent, "{context}: writes");
    } else {
        assert_eq!(packets(&plan.writes), recorded_packets(&calls, &left_out), "{context}: writes");
        let macros = calls.iter().find(|c| place_of(c) == Place::MacroBuffer);
        if left_out.contains(&Place::MacroBuffer) {
            assert_eq!(macro_bytes(&plan.writes), None, "{context}: macros");
        } else if let Some(call) = macros {
            let numbers: Vec<f64> = list(&list(at(call, "args"))[0]).iter().map(number).collect();
            let expected = whole_buffer(&numbers, current, &left_out);
            assert_eq!(macro_bytes(&plan.writes), Some(&expected), "{context}: macros");
        }
        let theirs = resolve_state(pool, at(recorded, "state"));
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
        let mut typed = Vec::new();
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
                    assert_text(&json(&read.file.to_value()), &json(&expected), &name);
                    let asked: Vec<usize> =
                        list(at(case, "asked")).iter().map(|i| number(i) as usize).collect();
                    // A macro that is left out whole is not one to confirm.
                    let asked: Vec<usize> = asked
                        .into_iter()
                        .filter(|&index| read.lost.iter().all(|l| l.place != Place::Macro { index }))
                        .collect();
                    if vial_gui {
                        assert_eq!(read.text_left_out, asked, "{name}: to confirm");
                    }
                    typed.extend(read.text_left_out.iter().map(|&index| (file_name.clone(), index)));
                    let checked = check_apply(&read, &current, &table, pool, at(case, "apply"), &name);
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
        println!("to confirm on {protocol}: {typed:?}");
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
            check_apply(&vil.into(), &current, &table, pool, at(case, "apply"), &name);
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
        if protocol == 5 {
            // PDF(1) has no number in protocol 5. A protocol 5 file names
            // SH_MOFF by a stand-in; a protocol 6 file holds its number,
            // which the firmware of every protocol shares.
            skips.push((vil, key(1, 1, 6), NoSuchKeycode));
            skips.push((pipette, key(1, 1, 6), NoSuchKeycode));
            if name.ends_with('5') {
                skips.push((vil, key(1, 1, 3), NoSuchKeycode));
                skips.push((pipette, key(1, 1, 3), NoSuchKeycode));
            }
        }
    }
    // Macros with bytes outside ASCII, when the file is converted to the other
    // protocol.
    if protocol == 5 {
        skips.extend([("full-6.pipette", macros(0), Macro), ("full-6.pipette", macros(3), Macro)]);
    } else {
        // Macro 1 has a number that is no key of protocol 6.
        skips.extend([0, 1, 3].map(|i| ("full-5.pipette", macros(i), Macro)));
        skips.push(("full-5.vil", macros(1), Macro));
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
        ("v2ShortSettings", Place::QmkSetting { qsid: 99 }, NotOnKeyboard),
        ("guiHexOther", encoder(0), NotOnKeyboard),
        ("guiHexSame", encoder(0), NotOnKeyboard),
        ("guiHexSame", encoder(1), NotOnKeyboard),
    ]);
    // QK_REPEAT_KEY, written by number, has no number in protocol 5.
    if protocol == 5 {
        skips.extend([
            ("guiHexOther", key(0, 0, 3), NoSuchKeycode),
            ("guiHexOther", encoder(1), NoSuchKeycode),
            ("guiHexOther", Place::TapDance { index: 1 }, NoSuchKeycode),
            ("guiHexOther", macros(1), Macro),
        ]);
    } else {
        skips.push(("guiHexOther", encoder(1), NotOnKeyboard));
    }
    // Values their setting cannot hold.
    for qsid in [1, 2, 5, 9] {
        skips.push(("guiSettingValues", Place::QmkSetting { qsid }, InvalidValue));
    }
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
