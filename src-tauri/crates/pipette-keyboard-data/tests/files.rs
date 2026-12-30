// SPDX-License-Identifier: GPL-2.0-or-later
// The files made of a keyboard on Vial protocols 5 and 6 (`.pipette`, the
// vial-gui `.vil`, keymap.c), against the recordings of the TypeScript.

#![allow(clippy::unwrap_used)]

mod common;
#[path = "common/virtual_keyboard.rs"]
mod virtual_keyboard;

use common::*;
use pipette_js_json::Value;
use pipette_keyboard_data::file_export::{ConnectedProtocols, keymap_c_of_file, vial_gui_of_file};
use pipette_keyboard_data::keymap_export::{KeymapExportInput, generate_keymap_c};
use pipette_keyboard_data::vial_gui_names::vial_gui_name;
use pipette_keyboard_data::vil_compat::{VilExportContext, vil_to_vial_gui_json};
use pipette_keyboard_data::{
    VilFile, keymap_c_table_for_file, load_pipette_file, read_layout_file, vial_gui_table_for_file,
};
use pipette_keycodes::{CustomKeycode, KeyboardContext, KeycodeTable};

#[test]
fn files_of_a_keyboard_are_byte_for_byte() {
    for protocol in [5, 6] {
        let made = fixture(&format!("files-{protocol}.json"));
        let states = list(at(&made, "states"));
        assert_eq!(states.len(), 5);
        for recorded in states {
            let name = format!("{} on {protocol}", text(at(recorded, "name")));
            let state = state_from(at(recorded, "state"));
            let definition = state.definition.as_ref().unwrap();
            let table = keyboard_table(protocol, definition, state.layers);

            let file = state.serialize(&table);
            assert_text(&file.to_json_pretty(), &text(at(recorded, "pipette")), &name);
            let vil = state.serialize_vial_gui(&table).unwrap();
            assert_text(
                &vil,
                &with_unsigned_settings(&with_vial_gui_names(&text(at(recorded, "vil")), &table)),
                &name,
            );
            assert_text(&state.keymap_c(&table).unwrap(), &text(at(recorded, "keymapC")), &name);

            // From the snapshot alone, with the tables built from it.
            let parsed = VilFile::parse(&text(at(recorded, "pipette"))).unwrap();
            let table = vial_gui_table_for_file(&parsed, None, protocol).unwrap();
            let connected = ConnectedProtocols { vial_protocol: f64::from(protocol), via_protocol: 9.0 };
            let vil = vial_gui_of_file(&parsed, None, connected, &table).unwrap();
            assert_text(
                &vil,
                &with_unsigned_settings(&with_vial_gui_names(&text(at(recorded, "snapshotVil")), &table)),
                &name,
            );
            let table = keymap_c_table_for_file(&parsed, None, protocol).unwrap();
            let c = keymap_c_of_file(&parsed, None, &table).unwrap();
            assert_text(&c, &text(at(recorded, "snapshotKeymapC")), &name);
        }
    }
}

#[test]
fn a_snapshot_without_protocol_or_definition_takes_the_keyboards() {
    for protocol in [5, 6] {
        let made = fixture(&format!("files-{protocol}.json"));
        for case in list(at(&made, "snapshots")) {
            let vil = VilFile::parse(&text(at(case, "vil"))).unwrap();
            let definition = at(case, "definition");
            let table = vial_gui_table_for_file(&vil, Some(definition), protocol).unwrap();
            let connected = ConnectedProtocols { vial_protocol: f64::from(protocol), via_protocol: 9.0 };
            let out = vial_gui_of_file(&vil, Some(definition), connected, &table).unwrap();
            assert_text(
                &out,
                &with_unsigned_settings(&with_vial_gui_names(&text(at(case, "snapshotVil")), &table)),
                "vil",
            );
            let table = keymap_c_table_for_file(&vil, Some(definition), protocol).unwrap();
            let c = keymap_c_of_file(&vil, Some(definition), &table).unwrap();
            assert_text(&c, &text(at(case, "snapshotKeymapC")), "keymap.c");
        }
    }
}

#[test]
fn the_loaded_virtual_keyboard_makes_the_recorded_files() {
    let mut state = virtual_keyboard::load();
    // The recording starts from an unlocked keyboard.
    state.unlocked = Some(true);
    let made = fixture("files-6.json");
    let recorded = list(at(&made, "states")).iter().find(|s| text(at(s, "name")) == "virtual").unwrap();
    assert_same(&state_value(&state), at(recorded, "state"), "state");
    let table = keyboard_table(6, state.definition.as_ref().unwrap(), state.layers);
    let pipette = state.serialize(&table).to_json_pretty();
    assert_text(&pipette, &text(at(recorded, "pipette")), "virtual");
}

#[test]
fn the_32_layers_of_an_export_table_change_no_name_but_a_layer_key() {
    for protocol in [5, 6] {
        let made = fixture(&format!("files-{protocol}.json"));
        for recorded in list(at(&made, "states")) {
            let vil = VilFile::parse(&text(at(recorded, "pipette"))).unwrap();
            let export = keymap_c_table_for_file(&vil, None, protocol).unwrap();
            // The same counts, with the layers of the file.
            let own = load_pipette_file(&vil).unwrap().table;
            for code in 0..=0xffff_i64 {
                for (ours, theirs) in [
                    (export.serialize(code), own.serialize(code)),
                    (export.serialize_for_c_export(code), own.serialize_for_c_export(code)),
                ] {
                    let layer_key = ["MO(", "DF(", "PDF(", "TG(", "TT(", "OSL(", "TO(", "FN_MO", "LT", "LM"]
                        .iter()
                        .any(|op| ours.starts_with(op));
                    assert!(ours == theirs || layer_key, "{code:#x} on {protocol}: {theirs} became {ours}");
                }
            }
        }
    }
}

#[test]
fn macros_and_a_new_definition_of_a_keyboard() {
    for protocol in [5, 6] {
        let made = fixture(&format!("files-{protocol}.json"));
        for recorded in list(at(&made, "states")) {
            let macros = state_from(at(recorded, "state")).macros();
            let macros = macros.map_or(Value::Null, |m| macros_value(&m));
            assert_same(&macros, at(recorded, "macros"), &text(at(recorded, "name")));
        }
        let states = list(at(&made, "states"));
        for case in list(at(&made, "definitions")) {
            let mut state = state_from(at(&states[0], "state"));
            state.encoder_count = 7;
            state.apply_definition(at(case, "definition")).unwrap();
            assert_same(&state_value(&state), at(case, "state"), "definition");
        }
    }
}

#[test]
fn hex_text_of_older_builds_opens_as_the_same_key_and_is_written_by_name() {
    for (protocol, old, host_nkro) in [(5, "0x5c09", 0x5c09), (6, "0x7011", 0x7011)] {
        let made = fixture(&format!("files-{protocol}.json"));
        let case = at(&made, "oldHex");
        let state = state_from(at(&list(at(&made, "states"))[0], "state"));
        let table = keyboard_table(protocol, state.definition.as_ref().unwrap(), state.layers);
        assert!(text(at(case, "raw")).contains(old));

        let read = read_layout_file(&text(at(case, "raw")), Some(protocol), &table).unwrap();
        assert!(read.lost.is_empty(), "{:?}", read.lost);
        let vil = read.file;
        assert_text(&json(&vil.to_value()), &text(at(case, "loaded")), "loaded");
        assert_eq!(number(at(vil.get("keymap").unwrap(), "0,0,0")), f64::from(host_nkro));

        let context = at(case, "context");
        let export = VilExportContext {
            rows: 1.0,
            cols: 6.0,
            layers: 1.0,
            encoder_count: 1.0,
            vial_protocol: f64::from(protocol),
            via_protocol: 9.0,
            macro_actions: list(at(context, "macroActions")).to_vec(),
        };
        let written = vil_to_vial_gui_json(&vil, &export, &table).unwrap();
        assert_text(&written, &with_vial_gui_names(&text(at(case, "vil")), &table), "vil");
        assert!(written.contains("MAGIC_HOST_NKRO") && !written.contains(old));
        let record = |key: &str| vil.get(key).unwrap().as_object().unwrap().clone();
        let c = generate_keymap_c(&KeymapExportInput {
            layers: 1.0,
            matrix_rows: 1.0,
            matrix_cols: 6.0,
            keymap: &record("keymap"),
            encoder_layout: &record("encoderLayout"),
            encoder_count: 1.0,
            serialize_keycode: &|code| table.serialize_for_c_export(code),
            custom_keycodes: None,
        })
        .unwrap();
        assert_text(&c, &text(at(case, "keymapC")), "keymap.c");
        assert!(c.contains("NK_ON") && !c.contains(old));

        let snapshot = VilFile::parse(&text(at(case, "snapshot"))).unwrap();
        let loaded = load_pipette_file(&snapshot).unwrap();
        let pipette = loaded.data.serialize(&loaded.table).to_json_pretty();
        let pool = list(at(&made, "pool"));
        let expected = &pool[number(at(at(at(case, "opened"), "ok"), "pipette")) as usize];
        assert_text(&pipette, &text(expected), "pipette");
        assert!(pipette.contains("MAGIC_HOST_NKRO") && !pipette.contains(old));
    }
}

#[test]
fn a_vil_file_holds_only_names_vial_gui_reads() {
    for case in list(&fixture("vial-gui.json")) {
        let context = at(case, "context");
        let n = |key: &str| number(at(context, key)) as u32;
        let protocol = n("vialProtocol") as i32;
        let custom = match at(context, "customKeycodes") {
            Value::Null => None,
            custom => Some(
                list(custom)
                    .iter()
                    .map(|c| CustomKeycode {
                        name: has(c, "name").map(text),
                        title: has(c, "title").map(text),
                        short_name: has(c, "shortName").map(text),
                    })
                    .collect(),
            ),
        };
        let table = KeycodeTable::for_keyboard(&KeyboardContext {
            vial_protocol: protocol,
            layers: n("layers"),
            macro_count: n("macroCount"),
            tap_dance_count: n("tapDanceCount"),
            custom_keycodes: custom,
            midi: text(at(context, "midi")),
            supported_features: list(at(context, "supportedFeatures")).iter().map(text).collect(),
        })
        .unwrap();
        let misread: Vec<(i64, i64)> = list(at(case, "misread"))
            .iter()
            .map(|range| (number(&list(range)[0]) as i64, number(&list(range)[1]) as i64))
            .collect();
        let mut hex = 0;
        for code in 0..=0xffff {
            let written = vial_gui_name(code, &table);
            let misreads = misread.iter().any(|&(low, high)| (low..=high).contains(&code));
            if written.starts_with("0x") {
                hex += 1;
            } else {
                assert!(!misreads, "{code:#x} {written} on {protocol}");
                assert_eq!(written, table.serialize(code));
            }
        }
        assert!(hex > 5000, "{hex}");
    }
}

#[test]
fn keymap_c_names_every_layer_key_whatever_the_snapshot_holds() {
    let made = fixture("files-6.json");
    let state = state_from(at(&list(at(&made, "states"))[0], "state"));
    let table = keyboard_table(6, state.definition.as_ref().unwrap(), 4);
    let mut file = state.serialize(&table);
    let mut keymap = file.get("keymap").unwrap().as_object().unwrap().clone();
    // MO(20) on a snapshot of 4 layers.
    keymap.insert("0,0,0", Value::Number(f64::from(0x5234)));
    file.set("keymap", Value::Object(keymap));
    let c_table = keymap_c_table_for_file(&file, None, 6).unwrap();
    assert!(keymap_c_of_file(&file, None, &c_table).unwrap().contains("MO(20)"));
    // The `.vil` file takes the snapshot's own layers.
    let vil_table = vial_gui_table_for_file(&file, None, 6).unwrap();
    let connected = ConnectedProtocols { vial_protocol: 6.0, via_protocol: 9.0 };
    let vil = vial_gui_of_file(&file, None, connected, &vil_table).unwrap();
    assert!(vil.contains("\"0x5234\"") && !vil.contains("MO(20)"));
}
