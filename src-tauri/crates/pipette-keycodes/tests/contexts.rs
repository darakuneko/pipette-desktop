// SPDX-License-Identifier: GPL-2.0-or-later
//! The tables of several protocols and keyboards, against the fixtures.

#![allow(clippy::unwrap_used)]

mod common;

use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock};

use common::{array, assert_blocks, int, keycode_json, parse, strings, text};
use pipette_keycodes::{
    Category, Keycode, KeycodeTable, build_mod_mask_keycode, extract_basic_key, extract_lt_layer,
    extract_mod_mask, get_tap_dance_index, is_mod_mask_keycode, is_modifiable_keycode, is_tap_dance_keycode,
};
use serde_json::{Value, json};

static FIXTURE: LazyLock<Value> = LazyLock::new(|| parse(include_str!("fixtures/contexts.json")));

/// The rows of `[start, length, ...]` runs over a pool.
fn pooled(pool: &str, runs: &Value) -> Vec<&'static Value> {
    let pool = array(&FIXTURE[pool]);
    array(runs)
        .chunks(2)
        .flat_map(|run| {
            let start = int(&run[0]) as usize;
            &pool[start..start + int(&run[1]) as usize]
        })
        .collect()
}

fn rows(runs: &Value) -> Vec<&'static Value> {
    pooled("rows", runs)
}

/// The recorded keycode at a position, or null.
fn expected(position: &Value) -> Value {
    position.as_u64().map_or(Value::Null, |i| FIXTURE["keycodes"][i as usize].clone())
}

fn actual(keycode: Option<&Arc<Keycode>>) -> Value {
    keycode.map_or(Value::Null, |kc| keycode_json(kc))
}

fn contexts() -> impl Iterator<Item = (&'static String, &'static Value, KeycodeTable)> {
    FIXTURE["contexts"].as_object().unwrap().iter().map(|(name, context)| {
        let table = common::table(&context["protocol"], &context["keyboard"]);
        (name, context, table)
    })
}

/// The protocol that is not the table's numbering.
fn other(protocol: i32) -> i32 {
    if protocol == 6 { 5 } else { 6 }
}

/// A view of a context's table. Each view builds its own table, so that the
/// protocol of the view is the first one its numbering is asked for.
fn view(context: &Value, view: &str) -> KeycodeTable {
    let table = common::table(&context["protocol"], &context["keyboard"]);
    let protocol = match view {
        "self" => None,
        "ser" => Some(other(table.protocol())),
        _ => Some(view.strip_prefix("ser").and_then(|p| p.parse().ok()).unwrap()),
    };
    table.with_protocol(protocol)
}

/// What reading names gives.
fn assert_readings(t: &KeycodeTable, recorded: &Value, at: &str) {
    for row in rows(&recorded["ids"]) {
        let id = text(&row[0]);
        assert_eq!(t.deserialize(id), int(&row[1]), "{at}: deserialize {id:?}");
    }
    for row in rows(&recorded["exprs"]) {
        let e = text(&row[0]);
        assert_eq!(t.decode_any_keycode(e), int(&row[1]), "{at}: decode {e:?}");
        assert_eq!(t.deserialize(e), int(&row[2]), "{at}: deserialize {e:?}");
    }
}

/// Everything derived from one number, as the recording writes it.
fn code_line(t: &KeycodeTable, code: i64) -> String {
    let predicates: String = [
        t.is_lm_keycode(code),
        is_mod_mask_keycode(code),
        is_modifiable_keycode(code),
        t.is_mod_tap_keycode(code),
        t.is_lt_keycode(code),
        t.is_sht_keycode(code),
        is_tap_dance_keycode(code),
        t.is_reset_keycode(code),
        t.is_macro_keycode(code),
    ]
    .iter()
    .map(|&b| if b { '1' } else { '0' })
    .collect();
    format!(
        "{}|{}|{}|{predicates}|{},{},{},{},{},{},{}",
        t.serialize(code),
        t.serialize_for_c_export(code),
        t.code_to_label(code),
        t.macro_index(code).map_or(-1, i64::from),
        get_tap_dance_index(code),
        extract_mod_mask(code),
        extract_basic_key(code),
        extract_lt_layer(code),
        t.extract_lm_layer(code),
        t.extract_lm_mod(code),
    )
}

#[test]
fn lists_and_maps() {
    for (name, context, table) in contexts() {
        let recorded = context["categories"].as_object().unwrap();
        let names: BTreeSet<&str> = Category::ALL_CATEGORIES.iter().map(|c| c.name()).collect();
        assert_eq!(names, recorded.keys().map(String::as_str).collect());
        for &category in Category::ALL_CATEGORIES {
            let expected: Vec<_> =
                pooled("keycodes", &recorded[category.name()]).into_iter().cloned().collect();
            let actual: Vec<_> = table.keycodes(category).iter().map(|kc| keycode_json(kc)).collect();
            assert_eq!(actual, expected, "{name}: {}", category.name());
        }
        for row in rows(&context["keycodesMap"]) {
            let id = text(&row[0]);
            assert_eq!(actual(table.find_keycode(id)), expected(&row[1]), "{name}: {id}");
        }
        for row in rows(&context["recorderAliases"]) {
            let alias = text(&row[0]);
            let kc = table.find_by_recorder_alias(alias).unwrap();
            assert_eq!(kc.qmk_id, text(&row[1]), "{name}: {alias}");
            assert!(kc.recorder_alias.contains(&alias));
        }
    }
}

#[test]
fn lookups() {
    for (name, context, table) in contexts() {
        for row in rows(&context["lookups"]) {
            let id = text(&row[0]);
            let at = |what: &str| format!("{name}: {what} of {id:?}");
            let found = [
                (table.find_keycode(id), 1, "find"),
                (table.find_by_qmk_id(id), 2, "find_by_qmk_id"),
                (table.find_outer_keycode(id), 3, "outer"),
                (table.find_inner_keycode(id), 4, "inner"),
                (table.find_by_recorder_alias(id), 5, "recorder"),
            ];
            for (keycode, column, what) in found {
                assert_eq!(actual(keycode), expected(&row[column]), "{}", at(what));
            }
            assert_eq!(json!(table.is_mask(id)), row[6], "{}", at("is_mask"));
            assert_eq!(table.keycode_label(id), text(&row[7]), "{}", at("label"));
            assert_eq!(json!(table.keycode_tooltip(id)), row[8], "{}", at("tooltip"));
            let key = table.keycode_tooltip_with(id, |kc| kc.tooltip_key.as_deref().map(Into::into));
            assert_eq!(json!(key), row[9], "{}", at("translated tooltip"));
            let label = table.resolve_snapshot_label(id);
            let label = json!({"outer": label.outer, "inner": label.inner, "masked": label.masked});
            assert_eq!(label, row[10], "{}", at("snapshot label"));
        }
        for row in rows(&context["byLabel"]) {
            let label = text(&row[0]);
            let kc = table.find_keycode_by_label(label);
            assert_eq!(actual(kc), expected(&row[1]), "{name}: label {label:?}");
        }
    }
}

#[test]
fn every_number_under_every_view() {
    for (name, context, _) in contexts() {
        for (view_name, recorded) in context["views"].as_object().unwrap() {
            let t = view(context, view_name);
            let at = format!("{name}/{view_name}");
            // The samples come first: a difference in them says more than a
            // block hash does.
            for row in rows(&recorded["samples"]) {
                let (code, line) = text(row).split_once('|').unwrap();
                let code: i64 = code.parse().unwrap();
                assert_eq!(code_line(&t, code), line, "{at}: code {code:#x}");
            }
            for row in rows(&recorded["rawcodes"]) {
                let code = int(&row[0]);
                let kc = t.find_by_code(code);
                assert_eq!(actual(kc), expected(&row[1]), "{at}: keycode of {code:#x}");
            }
            assert_blocks(&recorded["blocks"], &at, |code| code_line(&t, code));
        }
    }
}

#[test]
fn names_and_expressions_under_every_view() {
    for (name, context, _) in contexts() {
        for (view_name, recorded) in context["views"].as_object().unwrap() {
            let t = view(context, view_name);
            let at = format!("{name}/{view_name}");
            assert_readings(&t, recorded, &at);
            for row in rows(&recorded["normalized"]) {
                let id = text(&row[0]);
                assert_eq!(t.normalize(id), text(&row[1]), "{at}: normalize {id:?}");
                assert_eq!(json!(t.is_basic(id)), row[2], "{at}: is_basic {id:?}");
            }
            let mods: Vec<_> = t.available_lm_mods().iter().map(|kc| kc.qmk_id.to_string()).collect();
            assert_eq!(mods, strings(&recorded["lmMods"]), "{at}");
            for row in rows(&recorded["builds"]) {
                let (a, b) = (int(&row[0]), int(&row[1]));
                let built = [
                    build_mod_mask_keycode(a, b),
                    t.build_mod_tap_keycode(a, b),
                    t.build_lt_keycode(a, b),
                    t.build_sht_keycode(b),
                    t.build_lm_keycode(a, b),
                ];
                let expected: Vec<i64> = array(row)[2..].iter().map(int).collect();
                assert_eq!(built.to_vec(), expected, "{at}: build {a}, {b}");
            }
        }
    }
}

#[test]
fn names_are_read_with_the_numbers_of_another_protocol() {
    for (name, context, table) in contexts() {
        let t = table.with_protocol(Some(other(table.protocol())));
        assert_readings(&t, &context["read"], &format!("{name}/read"));
    }
}

#[test]
fn a_table_is_shared_between_threads_and_left_as_it_was() {
    let table = Arc::new(KeycodeTable::default());
    let shared = Arc::clone(&table);
    let other = std::thread::spawn(move || shared.with_protocol(Some(5)).serialize(0x7c00));
    assert_eq!(other.join().unwrap(), "RAG_T(KC_NO)");
    assert_eq!(table.serialize(0x7c00), "QK_BOOT");
    // Names and numbers change together, so what is read can be named again.
    let scoped = table.with_protocol(Some(5));
    assert_eq!(scoped.deserialize("QK_BOOT"), 0x5c00);
    assert_eq!(scoped.serialize(0x5c00), "QK_BOOT");
    assert!(scoped.is_reset_keycode(0x5c00));
    let unchanged = table.with_protocol(None);
    assert_eq!(unchanged.protocol(), 6);
    assert_eq!(unchanged.deserialize("QK_BOOT"), 0x7c00);
}
