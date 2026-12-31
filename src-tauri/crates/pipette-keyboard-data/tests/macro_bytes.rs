// SPDX-License-Identifier: GPL-2.0-or-later
// What the actions of a macro do not stand for: names that are no key, the
// bytes of a file and of a keyboard that a rewrite keeps.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use pipette_js_json::stringify;
use pipette_keyboard_data::macros::{
    held_macros, macro_actions_to_json, macro_shows_all, macros_of_file, parse_macro_input,
    serialize_macros_over,
};
use pipette_keyboard_data::vil_protocol::vil_for_keyboard;
use pipette_keyboard_data::{MacroAction, VilFile, load_pipette_file};
use pipette_keycodes::{KeyboardContext, KeycodeTable};

const V1: f64 = 1.0;
const V2: f64 = 2.0;

fn table(protocol: i32) -> KeycodeTable {
    KeycodeTable::for_keyboard(&KeyboardContext {
        vial_protocol: protocol,
        layers: 4,
        macro_count: 16,
        tap_dance_count: 32,
        custom_keycodes: None,
        midi: String::new(),
        supported_features: HashSet::new(),
    })
    .unwrap()
}

fn numbers(bytes: &[u8]) -> Vec<f64> {
    bytes.iter().map(|&b| f64::from(b)).collect()
}

fn named(json: &str) -> Vec<pipette_js_json::Value> {
    match pipette_js_json::parse(json).unwrap() {
        pipette_js_json::Value::Array(items) => items,
        other => panic!("{}", stringify(&other)),
    }
}

#[test]
fn a_keycode_name_that_is_not_known_is_refused() {
    let table = table(6);
    for name in ["KC_NOPE", "LSFT(KC_NOPE)", "M99999", ""] {
        let json = format!(r#"[["tap","KC_A","{name}"]]"#);
        assert_eq!(parse_macro_input(&json, 6, &table), None, "{name:?}");
    }
    for name in ["KC_NO", "0x0", "0", "00", "KC_A", "LSFT(KC_A)", "0x7e45"] {
        let json = format!(r#"[["tap","{name}"]]"#);
        assert!(parse_macro_input(&json, 6, &table).is_some(), "{name}");
    }
}

#[test]
fn every_name_written_is_taken_back() {
    for protocol in [5, 6] {
        let table = table(protocol);
        let refused: Vec<i64> = (1..=0xff00)
            .filter(|&code| {
                let json = macro_actions_to_json(&[MacroAction::Tap(vec![code])], &table);
                parse_macro_input(&json, protocol, &table).is_none()
            })
            .collect();
        assert_eq!(refused, Vec::<i64>::new(), "protocol {protocol}");
    }
}

#[test]
fn a_macro_that_cannot_be_read_by_name_is_read_from_the_bytes() {
    let table = table(6);
    let list = named(r#"[[["tap","KC_A","KC_FUTURE"]]]"#);
    let bytes = numbers(&[1, 1, 4, 1, 1, 5, 0]);
    assert_eq!(macros_of_file(&list, &bytes, V2, &table), [[MacroAction::Tap(vec![4, 5])]]);
    // Without bytes, the keys that are known stay.
    assert_eq!(macros_of_file(&list, &[], V2, &table), [[MacroAction::Tap(vec![4, 0])]]);
    let list = named(r#"[[["text","a\n"]]]"#);
    let bytes = numbers(&[0x61, 0x0a, 0]);
    let text = MacroAction::Text("a\n".into());
    assert_eq!(macros_of_file(&list, &bytes, V2, &table), [[text]]);
}

#[test]
fn a_file_shows_the_keys_its_bytes_hold() {
    let file = VilFile::parse(
        r#"{"uid":"0x1","vialProtocol":6,"keymap":{},"encoderLayout":{},"macros":[1,1,4,1,1,5,0],
        "macroJson":[[["tap","KC_A","KC_FUTURE"]]],"layoutOptions":0,"tapDance":[],"combo":[],
        "keyOverride":[],"altRepeatKey":[],"qmkSettings":{},
        "definition":{"name":"K","matrix":{"rows":1,"cols":1},"layouts":{"keymap":[["0,0"]]}}}"#,
    )
    .unwrap();
    let loaded = load_pipette_file(&file).unwrap();
    assert_eq!(loaded.data.parsed_macros, Some(vec![vec![MacroAction::Tap(vec![4, 5])]]));
}

#[test]
fn a_macro_with_more_than_its_actions_is_told() {
    for (bytes, protocol) in
        [(&[0x61, 0x0a][..], V2), (&[1, 1, 4, 1, 4, 2, 1, 1, 5, 0x45, 0x7e], V2), (&[], V2), (&[1, 4], V1)]
    {
        assert!(macro_shows_all(&numbers(bytes), protocol), "{bytes:?}");
    }
    for (bytes, protocol) in [(&[0x61, 1, 8][..], V2), (&[0x61, 1, 1], V2), (&[0x61, 1], V1)] {
        assert!(!macro_shows_all(&numbers(bytes), protocol), "{bytes:?}");
    }
}

#[test]
fn a_macro_written_over_keeps_the_bytes_that_read_as_it() {
    // Below the advanced protocol a tap code that ends a macro reads as a tap
    // of no keys.
    let stored = numbers(&[0x41, 1, 0, 0x42, 0]);
    let text = |t: &str| vec![MacroAction::Text(t.into())];
    let over = serialize_macros_over(&stored, &[text("A"), text("C")], V1, &HashSet::new());
    assert_eq!(over, numbers(&[0x41, 1, 0, 0x43, 0]));

    let unknown = numbers(&[1, 8, 0]);
    let empty = [Vec::new()];
    assert_eq!(serialize_macros_over(&unknown, &empty, V2, &HashSet::new()), unknown);
    assert_eq!(serialize_macros_over(&unknown, &empty, V2, &HashSet::from([0])), numbers(&[0]));
}

#[test]
fn the_actions_held_are_what_the_written_bytes_read_as() {
    let written = numbers(&[0x61, 0x0a, 0, 0x62, 0]);
    let text = |t: &str| vec![MacroAction::Text(t.into())];
    // A line feed is kept where the bytes have it; text the keyboard cannot
    // type is dropped from a macro the bytes do not hold.
    let held = held_macros(&written, &[text("a\n"), text("b\n")], V2);
    assert_eq!(held, [text("a\n"), Vec::new()]);
}

#[test]
fn a_change_of_protocol_keeps_the_bytes_of_a_macro_it_does_not_change() {
    let file = VilFile::parse(
        r#"{"uid":"0x1","vialProtocol":5,"keymap":{},"encoderLayout":{},
        "macros":[97,10,1,8,0,1,5,1,82,0],"macroJson":[[["text","a\n"]],[["tap","DF(1)"]]],
        "layoutOptions":0,"tapDance":[],"combo":[],"keyOverride":[],"altRepeatKey":[],
        "qmkSettings":{}}"#,
    )
    .unwrap();
    let (converted, lost) = vil_for_keyboard(&file, 6.0, &table(6)).unwrap();
    assert_eq!(converted.macros(), numbers(&[97, 10, 1, 8, 0, 1, 5, 65, 82, 0]));
    assert!(lost.is_empty());
}
