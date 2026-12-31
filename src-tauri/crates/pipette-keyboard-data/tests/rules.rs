// SPDX-License-Identifier: GPL-2.0-or-later
// The rules of applying a file where this build differs from the TypeScript:
// what is left out and reported, and what is converted.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_js_json::Value;
use pipette_keyboard_data::favorite_transfer::{plan_favorite_import, read_favorite_export_file};
use pipette_keyboard_data::vial_gui_names::vial_gui_name;
use pipette_keyboard_data::{
    ApplyPlan, DeviceWrite, KeyboardData, LayoutFile, Place, SkipReason, Skipped, VilFile,
    plan_apply_vil_file, read_layout_file,
};
use pipette_keycodes::KeycodeTable;

/// The recorded virtual keyboard of `protocol` and its keycodes.
fn keyboard(protocol: i32) -> (KeyboardData, KeycodeTable) {
    let made = fixture(&format!("files-{protocol}.json"));
    let data = state_from(at(&list(at(&made, "states"))[0], "state"));
    let table = keyboard_table(protocol, data.definition.as_ref().unwrap(), data.layers);
    (data, table)
}

fn parse(json: &str) -> Value {
    pipette_js_json::parse(json).unwrap()
}

fn plan(file: impl Into<LayoutFile>, data: &KeyboardData, table: &KeycodeTable) -> ApplyPlan {
    plan_apply_vil_file(&file.into(), data, table).unwrap()
}

fn skipped(place: Place, reason: SkipReason) -> Skipped {
    Skipped::new(place, reason)
}

fn macro_bytes(plan: &ApplyPlan) -> Vec<u8> {
    plan.writes
        .iter()
        .find_map(|w| match w {
            DeviceWrite::MacroBuffer(bytes) => Some(bytes.clone()),
            _ => None,
        })
        .unwrap()
}

/// `bytes` and zeros up to the virtual keyboard's buffer size.
fn whole(bytes: &[u8]) -> Vec<u8> {
    let mut buffer = bytes.to_vec();
    buffer.resize(900, 0);
    buffer
}

fn set(file: &mut VilFile, key: &str, json: &str) {
    file.set(key, parse(json));
}

/// The keyboard's own file with nothing in its parts.
fn empty_file(data: &KeyboardData, table: &KeycodeTable) -> VilFile {
    let mut file = data.serialize(table);
    for key in ["keymap", "encoderLayout", "qmkSettings"] {
        set(&mut file, key, "{}");
    }
    for key in ["tapDance", "combo", "keyOverride", "altRepeatKey", "macros", "layerNames"] {
        set(&mut file, key, "[]");
    }
    file.set("macroJson", Value::Null);
    file
}

#[test]
fn an_entry_with_a_key_the_keyboard_lacks_is_kept_and_reported() {
    let (data, table) = keyboard(5);
    let mut file = data.serialize(&table);
    // 0x999c3 is a stand-in; index 0 of each list holds the sample entry.
    for (key, field, index) in [
        ("tapDance", "onTap", 0),
        ("combo", "key1", 1),
        ("keyOverride", "triggerKey", 2),
        ("altRepeatKey", "altKey", 3),
    ] {
        let mut entries = list(file.get(key).unwrap()).to_vec();
        let mut entry = entries[0].as_object().unwrap().clone();
        entry.insert(field, Value::Number(f64::from(0x999c3)));
        entries[index] = Value::Object(entry);
        file.set(key, Value::Array(entries));
    }
    let plan = plan(file, &data, &table);
    let reason = SkipReason::NoSuchKeycode;
    assert_eq!(
        plan.skipped,
        [
            skipped(Place::TapDance { index: 0 }, reason),
            skipped(Place::Combo { index: 1 }, reason),
            skipped(Place::KeyOverride { index: 2 }, reason),
            skipped(Place::AltRepeatKey { index: 3 }, reason),
        ]
    );
    assert_eq!(plan.state.tap_dance_entries, data.tap_dance_entries);
    assert_eq!(plan.state.combo_entries, data.combo_entries);
    assert_eq!(plan.state.key_override_entries, data.key_override_entries);
    assert_eq!(plan.state.alt_repeat_key_entries, data.alt_repeat_key_entries);
    let written = plan.writes.iter().filter(|w| {
        matches!(
            w,
            DeviceWrite::TapDance { index: 0, .. }
                | DeviceWrite::Combo { index: 1, .. }
                | DeviceWrite::KeyOverride { index: 2, .. }
                | DeviceWrite::AltRepeatKey { index: 3, .. }
        )
    });
    assert_eq!(written.count(), 0);
}

#[test]
fn what_a_file_does_not_mention_stays_and_positions_beyond_are_reported() {
    let (mut data, table) = keyboard(6);
    data.layer_names = ["Base", "Sym", "Nav", "Fn"].map(Into::into).to_vec();
    let mut file = empty_file(&data, &table);
    set(&mut file, "keymap", r#"{"0,0,0":5,"4,0,0":5,"0,5,0":5,"0,0,14":5}"#);
    set(&mut file, "encoderLayout", r#"{"0,0,0":5,"0,0,1":-1}"#);
    set(&mut file, "layoutOptions", "-1");
    set(&mut file, "qmkSettings", r#"{"7":[1,0],"200":[1]}"#);
    let plan = plan(file, &data, &table);
    let off = SkipReason::NotOnKeyboard;
    assert_eq!(
        plan.skipped,
        [
            skipped(Place::Key { layer: 4, row: 0, col: 0 }, off),
            skipped(Place::Key { layer: 0, row: 5, col: 0 }, off),
            skipped(Place::Key { layer: 0, row: 0, col: 14 }, off),
            skipped(Place::Encoder { layer: 0, index: 0, direction: 0 }, off),
            skipped(Place::QmkSetting { qsid: 200 }, off),
        ]
    );
    let mut expected = data.clone();
    expected.keymap.insert("0,0,0", Value::Number(5.0));
    expected.qmk_settings_values.insert("7", parse("[1,0]"));
    assert_same(&state_value(&plan.state), &state_value(&expected), "state");
    assert_eq!(plan.layer_names, None);
    assert_eq!(plan.writes.len(), 2);
}

#[test]
fn layer_names_the_file_has_are_saved() {
    let (mut data, table) = keyboard(6);
    data.layer_names = ["Base", "Sym", "Nav", "Fn"].map(Into::into).to_vec();
    let mut file = empty_file(&data, &table);
    set(&mut file, "layerNames", r#"["A","","","","E"]"#);
    let plan = plan(file, &data, &table);
    let names: Vec<_> = ["A", "", "", ""].map(Into::into).to_vec();
    assert_eq!(plan.layer_names, Some(names.clone()));
    assert_eq!(plan.state.layer_names, names);
    assert_eq!(plan.skipped, [skipped(Place::LayerName { layer: 4 }, SkipReason::NotOnKeyboard)]);
    // A vial-gui file has no names.
    let own = data.serialize_vial_gui(&table).unwrap();
    let read = read_layout_file(&own, Some(6), &table).unwrap();
    let plan = plan_apply_vil_file(&read, &data, &table).unwrap();
    assert_eq!(plan.layer_names, None);
    assert_eq!(plan.state.layer_names, data.layer_names);
}

#[test]
fn the_plan_says_when_the_file_is_of_another_keyboard_or_an_unknown_protocol() {
    let (data, table) = keyboard(6);
    let file = data.serialize(&table);
    let own = plan(file.clone(), &data, &table);
    assert!(!own.other_keyboard && !own.unknown_protocol);
    // The same number written another way.
    let mut same = file.clone();
    same.set("uid", js_text(&data.uid.to_string_lossy().to_uppercase().replacen("0X", "0x", 1)));
    assert!(!plan(same, &data, &table).other_keyboard);
    let mut other = file.clone();
    other.set("uid", js_text("0x1234"));
    assert!(plan(other.clone(), &data, &table).other_keyboard);
    let mut none = data.clone();
    none.uid = "0x0".into();
    assert!(!plan(other, &none, &table).other_keyboard);
    for protocol in [None, Some(9.0), Some(-1.0)] {
        let mut object = file.object().clone();
        match protocol {
            Some(protocol) => object.insert("vialProtocol", Value::Number(protocol)),
            None => object.remove("vialProtocol"),
        };
        let file = VilFile::from_value(Value::Object(object)).unwrap();
        assert!(plan(file, &data, &table).unknown_protocol, "{protocol:?}");
    }
}

#[test]
fn a_file_with_fewer_macros_empties_the_rest() {
    let (data, table) = keyboard(6);
    let raw = r#"{"version":1,"uid":1,"layout":[],"macro":[[["text","ab"]]]}"#;
    let read = read_layout_file(raw, Some(6), &table).unwrap();
    let plan = plan_apply_vil_file(&read, &data, &table).unwrap();
    assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
    assert_eq!(macro_bytes(&plan), whole(b"ab\0"));
}

#[test]
fn a_macro_with_an_unknown_name_is_left_as_the_keyboard_has_it() {
    let (mut data, table) = keyboard(6);
    let held = b"one\0two\0three\0four\0five\0six\0";
    data.macro_buffer = whole(held).iter().map(|&b| f64::from(b)).collect();
    let raw = r#"{"version":1,"uid":1,"layout":[[["USER40","M200","BOGUS_KEY","KC_NO"]]],"layout_options":0,
        "macro":[[["text","caf\u00e9"],["tap","KC_ENTER"]],[["text","a\tb"]],[["tap","KC_A","NOT_A_KEY"]],
        [["tap","M200"]],[["tap","KC_B"]],[["nope"]]]}"#;
    let read = read_layout_file(raw, Some(6), &table).unwrap();
    let plan = plan_apply_vil_file(&read, &data, &table).unwrap();
    let lost = |index| skipped(Place::Macro { index }, SkipReason::Macro);
    let key = |col| skipped(Place::Key { layer: 0, row: 0, col }, SkipReason::NoSuchKeycode);
    assert_eq!(plan.skipped, [key(0), key(1), key(2), lost(2), lost(3), lost(5)]);
    // Text outside printable ASCII is taken out, and the macros are named.
    assert_eq!(read.text_left_out, [0, 1]);
    assert_eq!(plan.text_left_out, [0, 1]);
    assert_eq!(macro_bytes(&plan), whole(b"caf\x01\x01\x28\0ab\0three\0four\0\x01\x01\x05\0six\0"));
    // The unknown names leave the keys; KC_NO is written.
    for col in 0..3 {
        let key = format!("0,0,{col}");
        assert_eq!(plan.state.keymap.get(&key), data.keymap.get(&key));
    }
    assert_eq!(plan.state.keymap.get("0,0,3"), Some(&Value::Number(0.0)));
}

#[test]
fn a_snapshot_macro_whose_text_is_not_in_its_bytes_is_written_without_it_and_named() {
    let (data, table) = keyboard(6);
    let mut file = empty_file(&data, &table);
    // The editor saved text the buffer cannot hold; the bytes of the second
    // macro are the text a keyboard holds.
    set(&mut file, "macroJson", r#"[[["text","é"],["tap","KC_A"]],[["text","é"]]]"#);
    set(&mut file, "macros", "[1,1,4,0,233,0]");
    let text = json(&file.to_value());
    let snapshot = plan(file, &data, &table);
    assert!(snapshot.skipped.is_empty(), "{:?}", snapshot.skipped);
    assert_eq!(snapshot.text_left_out, [0]);
    assert_eq!(macro_bytes(&snapshot), whole(b"\x01\x01\x04\0\xe9\0"));
    // Read from a file, the macro is named before anything is planned.
    assert_eq!(read_layout_file(&text, Some(6), &table).unwrap().text_left_out, [0]);
}

#[test]
fn a_protocol_5_backup_keeps_its_stand_in_keys_in_macros() {
    let (data, table) = keyboard(5);
    let mut file = empty_file(&data, &table);
    // RM_OFF, a stand-in within 16 bits.
    set(&mut file, "macros", "[1,5,145,153,0]");
    let snapshot = plan(file, &data, &table);
    assert!(snapshot.skipped.is_empty(), "{:?}", snapshot.skipped);
    assert_eq!(macro_bytes(&snapshot), whole(&[1, 5, 0x91, 0x99, 0]));

    // By name: only the macro with a number above 16 bits is left out.
    let raw = r#"{"version":1,"uid":1,"layout":[],"macro":[[["tap","RM_OFF","QK_REBOOT"]],
        [["tap","SH_T(KC_A)"]],[["tap","QK_CAPS_WORD_TOGGLE","QK_LAYER_LOCK"]]]}"#;
    let read = read_layout_file(raw, Some(5), &table).unwrap();
    assert_eq!(read.lost, [skipped(Place::Macro { index: 1 }, SkipReason::Macro)]);
    let plan = plan_apply_vil_file(&read, &data, &table).unwrap();
    let held = macro_bytes(&plan);
    assert_eq!(held[..5], [1, 5, 0x91, 0x99, 1]);
}

#[test]
fn macros_are_converted_between_the_two_formats() {
    let (data, table) = keyboard(5);
    // A protocol 1 file: tap KC_A, then hold and release KC_B.
    let mut file = empty_file(&data, &table);
    set(&mut file, "vialProtocol", "1");
    set(&mut file, "macros", "[1,4,2,5,3,5,0]");
    let up = plan(file, &data, &table);
    assert!(up.skipped.is_empty(), "{:?}", up.skipped);
    assert_eq!(macro_bytes(&up), whole(&[1, 1, 4, 1, 2, 5, 1, 3, 5, 0]));

    // The other way, on a protocol 1 keyboard: a delay and a 2-byte keycode
    // have no place there.
    let (mut old, table) = keyboard(5);
    old.vial_protocol = 1.0;
    let held = whole(b"one\0two\0three\0");
    old.macro_buffer = held.iter().map(|&b| f64::from(b)).collect();
    let mut file = empty_file(&old, &table);
    set(&mut file, "vialProtocol", "5");
    set(&mut file, "macros", "[1,1,4,0,1,4,2,1,0,1,5,65,82,0]");
    let down = plan(file, &old, &table);
    let lost = |index| skipped(Place::Macro { index }, SkipReason::Macro);
    assert_eq!(down.skipped, [lost(1), lost(2)]);
    assert_eq!(macro_bytes(&down), whole(b"\x01\x04\0two\0three\0"));
}

#[test]
fn keys_the_other_protocol_lacks_are_kept_and_reported() {
    let (_, table6) = keyboard(6);
    let (data, table) = keyboard(5);
    let mut file = empty_file(&data, &table);
    set(&mut file, "vialProtocol", "6");
    let code = |name: &str| Value::Number(table6.deserialize(name) as f64);
    let mut keymap = pipette_js_json::Object::new();
    keymap.insert("0,0,0", code("QK_REPEAT_KEY"));
    keymap.insert("0,0,1", code("KC_A"));
    file.set("keymap", Value::Object(keymap));
    let plan = plan(file, &data, &table);
    let place = Place::Key { layer: 0, row: 0, col: 0 };
    assert_eq!(plan.skipped, [skipped(place, SkipReason::NoSuchKeycode)]);
    assert_eq!(plan.state.keymap.get("0,0,0"), data.keymap.get("0,0,0"));
    let keycodes = plan.writes.iter().filter(|w| matches!(w, DeviceWrite::Keycode { .. }));
    assert_eq!(keycodes.count(), 1);
}

#[test]
fn vial_gui_settings_take_the_bytes_of_their_setting() {
    let (data, table) = keyboard(6);
    let raw = r#"{"version":1,"uid":1,"layout":[],"settings":{"7":150,"5":0,"1":-1}}"#;
    let read = read_layout_file(raw, Some(6), &table).unwrap();
    let plan = plan_apply_vil_file(&read, &data, &table).unwrap();
    let place = Place::QmkSetting { qsid: 1 };
    assert_eq!(plan.skipped, [skipped(place, SkipReason::InvalidValue)]);
    assert_eq!(plan.state.qmk_settings_values.get("7"), Some(&parse("[150,0]")));
    assert_eq!(plan.state.qmk_settings_values.get("5"), Some(&parse("[0]")));
    assert_eq!(plan.state.qmk_settings_values.get("1"), data.qmk_settings_values.get("1"));
}

#[test]
fn a_hex_key_the_keyboard_protocol_lacks_is_kept_and_reported() {
    let (data, table) = keyboard(5);
    // QK_REPEAT_KEY of protocol 6, which protocol 5 lacks, and MO(1).
    let raw = r#"{"version":1,"uid":1,"vial_protocol":6,"layout":[[["0x7c79","0x5221"]]],"layout_options":0,
        "macro":[[["tap","0x7c79"]],[["tap","0x5221"]]]}"#;
    let read = read_layout_file(raw, Some(5), &table).unwrap();
    let plan = plan_apply_vil_file(&read, &data, &table).unwrap();
    let key = Place::Key { layer: 0, row: 0, col: 0 };
    let lost = skipped(Place::Macro { index: 0 }, SkipReason::Macro);
    assert_eq!(plan.skipped, [skipped(key, SkipReason::NoSuchKeycode), lost]);
    assert_eq!(plan.state.keymap.get("0,0,0"), data.keymap.get("0,0,0"));
    let layer_key = Value::Number(table.deserialize("MO(1)") as f64);
    assert_eq!(plan.state.keymap.get("0,0,1"), Some(&layer_key));
}

#[test]
fn a_setting_value_its_setting_cannot_hold_is_reported() {
    let (data, table) = keyboard(6);
    let raw = r#"{"version":1,"uid":1,"layout":[],"settings":{"7":70000,"5":1.5,"2":true,"1":255}}"#;
    let read = read_layout_file(raw, Some(6), &table).unwrap();
    let plan = plan_apply_vil_file(&read, &data, &table).unwrap();
    let invalid = |qsid| skipped(Place::QmkSetting { qsid }, SkipReason::InvalidValue);
    let mut places = plan.skipped.clone();
    places.sort_by_key(|s| format!("{:?}", s.place));
    assert_eq!(places, [invalid(2), invalid(5), invalid(7)]);
    assert_eq!(plan.state.qmk_settings_values.get("1"), Some(&parse("[255]")));
}

#[test]
fn a_setting_stored_with_too_few_bytes_is_written_with_all_of_them() {
    let (data, table) = keyboard(6);
    let mut file = empty_file(&data, &table);
    set(&mut file, "qmkSettings", r#"{"7":[150]}"#);
    let plan = plan(file, &data, &table);
    assert_eq!(
        plan.writes.iter().find_map(|w| match w {
            DeviceWrite::QmkSetting { qsid: 7, data } => Some(data.clone()),
            _ => None,
        }),
        Some(vec![150, 0])
    );
    assert_eq!(plan.state.qmk_settings_values.get("7"), Some(&parse("[150,0]")));
}

#[test]
fn a_favorite_with_an_unknown_name_is_left_out() {
    let raw = r#"{"app":"pipette","version":3,"scope":"fav","exportedAt":"x","vial_protocol":6,"categories":
        {"combo":[{"label":"a","savedAt":"s","data":{"key1":"NOPE","key2":0,"key3":0,"key4":0,"output":0}},
        {"label":"b","savedAt":"s","data":{"key1":"M1","key2":"KC_NO","key3":0,"key4":0,"output":0}}]}}"#;
    let plan = plan_favorite_import(&read_favorite_export_file(raw).unwrap());
    assert_eq!(plan.skipped, 1);
    let body = plan.batches[0].entries[0].body.to_string_lossy().into_owned();
    assert!(body.contains(r#""key1":30465,"key2":0"#), "{body}");
}

#[test]
fn a_4_byte_setting_with_its_top_bit_set_is_unsigned_in_a_vil_file() {
    let (mut data, table) = keyboard(6);
    data.qmk_settings_values.insert("21", parse("[1,0,0,128]"));
    let own = data.serialize_vial_gui(&table).unwrap();
    assert!(own.contains("\"21\": 2147483649"), "{own}");
    // Older files hold the negative number of the same bits.
    let older = own.replace("\"21\": 2147483649", "\"21\": -2147483647");
    let mut before = data.clone();
    before.qmk_settings_values.insert("21", parse("[0,0,0,0]"));
    for written in [own, older] {
        let read = read_layout_file(&written, Some(6), &table).unwrap();
        assert!(read.lost.is_empty(), "{:?}", read.lost);
        let plan = plan_apply_vil_file(&read, &before, &table).unwrap();
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
        assert_eq!(plan.state.qmk_settings_values.get("21"), Some(&parse("[1,0,0,128]")));
    }
}

#[test]
fn a_vial_gui_file_writes_a_number_only_where_the_protocol_says_its_key() {
    let (_, table) = keyboard(6);
    let code = table.deserialize("QK_LEADER");
    assert_eq!(vial_gui_name(code, &table), format!("0x{code:x}"));
    let unknown = table.with_protocol(Some(9));
    assert_eq!(vial_gui_name(code, &unknown), unknown.serialize(code));
}
