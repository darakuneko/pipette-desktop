// SPDX-License-Identifier: GPL-2.0-or-later
//! The functions beside the keycode table, against the fixtures.

#![allow(clippy::unwrap_used)]

mod common;

use common::{array, assert_blocks, int, parse, text};
use indexmap::IndexMap;
use pipette_keycodes::{
    KeycodeGroup, KeycodeTable, LayerOpKind, ParsedLayoutEntry, build_keymap_rewrite_table, convert_keycode,
    first_code_point, forward_map, get_layer_op_target, is_keycode_number, is_keycode_value,
    is_known_vial_protocol, is_macro_keycode_number, keycode_group, keycode_tooltip_key, keycodes_differ,
    parse_layout_entry, reverse_map, rewrite_numeric_keycode, sanitize_qmk_id_for_key,
};
use serde_json::{Value, json};

fn misc() -> Value {
    parse(include_str!("fixtures/misc.json"))
}

fn keymap() -> Value {
    parse(include_str!("fixtures/keymap.json"))
}

fn ordered(pairs: &Value) -> IndexMap<String, String> {
    array(pairs).iter().map(|p| (text(&p[0]).to_string(), text(&p[1]).to_string())).collect()
}

/// A recording of a number to number mapping: the changed samples, then every
/// 16-bit number by block.
fn assert_mapping(recorded: &Value, context: &str, map: impl Fn(i64) -> i64) {
    for row in array(&recorded["samples"]) {
        let code = int(&row[0]);
        assert_eq!(map(code), int(&row[1]), "{context}: code {code:#x}");
    }
    assert_blocks(&recorded["blocks"], context, |code| map(code).to_string());
}

#[test]
fn protocol_tables() {
    let tables = &misc()["tables"];
    for (protocol, name) in [(5, "v5"), (6, "v6")] {
        let t = KeycodeTable::new(protocol);
        for row in array(&tables[name]["kc"]) {
            let key = text(&row[0]);
            assert_eq!(t.resolve(key), Some(int(&row[1])), "{name}: {key}");
        }
        assert_eq!(t.resolve("NONEXISTENT_KEY"), None);
    }
}

#[test]
fn conversion_between_protocols() {
    let misc = misc();
    for recorded in array(&misc["convert"]) {
        let (from, to) = (int(&recorded["from"]) as i32, int(&recorded["to"]) as i32);
        let context = format!("convert {from} to {to}");
        assert_eq!(json!(keycodes_differ(Some(from), to)), recorded["differ"]);
        assert_mapping(recorded, &context, |code| convert_keycode(code, from, to));
    }
    for row in array(&misc["known"]) {
        let protocol = int(&row[0]) as i32;
        assert_eq!(json!(is_known_vial_protocol(Some(protocol))), row[1]);
    }
    assert!(!is_known_vial_protocol(None));
    assert!(!keycodes_differ(None, 6));
}

#[test]
fn keycode_ranges() {
    for row in array(&misc()["range"]) {
        let value: f64 = text(&row[0]).parse().unwrap();
        assert_eq!(json!(is_keycode_value(value)), row[1], "{value}");
        if value.fract() == 0.0 && value.abs() < 1e18 {
            assert_eq!(json!(is_keycode_number(value as i64)), row[1], "{value}");
        }
        // A macro holds no fraction, and no number beyond `i64` is a keycode.
        let macros =
            [0, 1, 2, 5, 6].map(|p| value.fract() == 0.0 && is_macro_keycode_number(value as i64, p));
        assert_eq!(json!(macros), row[2], "{value}");
    }
}

#[test]
fn groups_and_layer_ops() {
    for row in array(&misc()["classify"]) {
        let id = text(&row[0]);
        let group = match keycode_group(id) {
            KeycodeGroup::Modifier => "modifier",
            KeycodeGroup::Char => "char",
            KeycodeGroup::LayerOp => "layerOp",
            KeycodeGroup::Other => "other",
        };
        assert_eq!(group, text(&row[1]), "group of {id:?}");
        let target = get_layer_op_target(id).map(|t| {
            let kind = match t.kind {
                LayerOpKind::Press => "press",
                LayerOpKind::Hold => "hold",
            };
            (t.layer, kind)
        });
        // A layer too large for `u64` saturates.
        let expected = (!row[2].is_null()).then(|| {
            let layer = row[2]["layer"].as_f64().unwrap() as u64;
            (layer, text(&row[2]["kind"]))
        });
        assert_eq!(target, expected, "layer op of {id:?}");
    }
}

#[test]
fn tooltip_keys() {
    for row in array(&misc()["tooltipKeys"]) {
        let id = text(&row[0]);
        assert_eq!(sanitize_qmk_id_for_key(id), text(&row[1]), "{id:?}");
        assert_eq!(keycode_tooltip_key(id), text(&row[2]), "{id:?}");
    }
}

#[test]
fn keyboards_beyond_the_protocol_tables() {
    for row in array(&misc()["errors"]) {
        let result = KeycodeTable::for_keyboard(&common::keyboard(&row[0]));
        let message = result.err().map(|e| e.to_string());
        assert_eq!(json!(message), row[1], "{}", row[0]);
    }
}

fn entry_json(entry: &ParsedLayoutEntry) -> Value {
    let mut value = json!({"base": entry.base});
    if let Some(shift) = &entry.shift {
        value["shift"] = json!(shift);
    }
    if let Some(altgr) = &entry.altgr {
        value["altgr"] = json!(altgr);
    }
    value
}

#[test]
fn layout_strings_and_maps() {
    let layout = &keymap()["layoutParse"];
    for row in array(&layout["entries"]) {
        let raw = text(&row[0]);
        assert_eq!(entry_json(&parse_layout_entry(raw)), row[1], "{raw:?}");
        let first = first_code_point(raw).map(String::from);
        assert_eq!(json!(first), row[2], "{raw:?}");
    }
    for recorded in array(&layout["layouts"]) {
        let map = ordered(&recorded["map"]);
        let forward: Vec<Value> =
            forward_map(&map).iter().map(|(key, entry)| json!([key, entry_json(entry)])).collect();
        assert_eq!(json!(forward), recorded["forward"], "{map:?}");
        let reverse: Vec<Value> = reverse_map(&map).iter().map(|(c, key)| json!([c, key])).collect();
        assert_eq!(json!(reverse), recorded["reverse"], "{map:?}");
    }
}

#[test]
fn key_label_maps() {
    for recorded in array(&keymap()["keymap"]) {
        let name = text(&recorded["context"]);
        let t = common::table(&recorded["protocol"], &recorded["keyboard"]);
        for case in array(&recorded["maps"]) {
            let map = ordered(&case["map"]);
            let context = format!("{name}: {map:?}");
            match build_keymap_rewrite_table(&t, &map) {
                Ok(table) => {
                    let pairs: Vec<[&str; 2]> = table.iter().map(|(a, b)| [a, b]).collect();
                    assert_eq!(table.len(), pairs.len());
                    assert!(pairs.iter().all(|[a, b]| table.get(a) == Some(b)));
                    assert_eq!(json!(pairs), case["table"], "{context}");
                    assert_mapping(&case["rewrite"], &context, |code| {
                        rewrite_numeric_keycode(&t, code, &table)
                    });
                }
                Err(error) => assert_eq!(json!(error), case["error"], "{context}"),
            }
        }
    }
}
