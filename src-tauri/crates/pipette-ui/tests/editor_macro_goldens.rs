// SPDX-License-Identifier: GPL-2.0-or-later
//! The macro editor's decisions against what the React editor showed and saved
//! (scripts/port-goldens/pipette-ui-macros.ts), and the rules of its own: the
//! memory limit, macros it cannot show, and changes from outside.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pipette_keyboard_data::MacroAction;
use pipette_keyboard_data::macros::{macro_actions_to_json, parse_macro_input};
use pipette_keycodes::{KeyboardContext, KeycodeTable};
use pipette_ui::editors::macros::draft::MacroSet;
use pipette_ui::editors::macros::recorder::Recorder;
use pipette_ui::editors::macros::session::{ActionKind, MacroSaveStep, MacroSession, Place, read_delay};
use serde_json::{Value, json};

const SIZE: usize = 900;

fn table(protocol: i32) -> Arc<KeycodeTable> {
    let features = ["caps_word", "layer_lock", "persistent_default_layer", "repeat_key"];
    let keyboard = KeyboardContext {
        vial_protocol: protocol,
        layers: 4,
        macro_count: 16,
        tap_dance_count: 32,
        custom_keycodes: None,
        midi: String::new(),
        supported_features: features.iter().map(|f| (*f).to_owned()).collect::<HashSet<_>>(),
    };
    Arc::new(KeycodeTable::for_keyboard(&keyboard).expect("the keycodes are known"))
}

fn bytes(value: &Value) -> Vec<f64> {
    value.as_array().expect("bytes").iter().map(|n| n.as_f64().expect("a byte")).collect()
}

/// The buffer of the recorded macros, each ended by 0.
fn buffer(macros: &Value) -> Vec<f64> {
    macros.as_array().expect("macros").iter().flat_map(|m| bytes(m).into_iter().chain([0.])).collect()
}

fn session(
    table: &Arc<KeycodeTable>,
    buffer: &[f64],
    count: usize,
    size: usize,
    protocol: i32,
    active: usize,
) -> MacroSession {
    let macros = MacroSet::new(buffer, count, size, protocol);
    MacroSession::new(table.clone(), macros, protocol, active)
}

/// What the editor shows of the rows.
fn rows(session: &MacroSession) -> Value {
    let row = |at: usize, action: &MacroAction| {
        let selected = session.selected().filter(|place| place.action == at);
        let fields = action.keycodes().map_or(0, <[i64]>::len);
        let selected = selected.and_then(|place| (place.key < fields).then_some(place.key as i64));
        let input = match action {
            MacroAction::Text(text) => Some(text.to_string_lossy().into_owned()),
            MacroAction::Delay(delay) => Some(format!("{delay}")),
            _ => None,
        };
        json!({ "fields": fields, "selected": selected.unwrap_or(-1), "input": input })
    };
    let editing = session.selected().map(|place| place.action);
    let shown = session.actions().iter().enumerate();
    shown.filter(|(at, _)| editing.is_none_or(|e| e == *at)).map(|(at, a)| row(at, a)).collect()
}

#[test]
fn every_step_shows_and_saves_what_react_does() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/editors-macros.json")).expect("JSON");
    for case in fixture["cases"].as_array().expect("cases") {
        let name = case["name"].as_str().expect("a name");
        let protocol = case["protocol"].as_i64().expect("a protocol") as i32;
        let table = table(protocol);
        let count = case["macros"].as_array().expect("macros").len();
        let index = case["index"].as_u64().expect("an index") as usize;
        let advance = case["autoAdvance"].as_bool().expect("a flag");
        let mut unlocked = case["unlocked"].as_bool().expect("a flag");
        let mut editor = session(&table, &buffer(&case["macros"]), count, SIZE, protocol, index);
        let (mut closes, mut unlocks) = (0, 0);
        for (at, expected) in case["steps"].as_array().expect("steps").iter().enumerate() {
            let context = format!("{name}, step {at}: {}", expected["step"]);
            let mut saves = Vec::new();
            if let Some(step) = expected["step"].as_array() {
                let text = |i: usize| step[i].as_str().expect("a text");
                let number = |i: usize| step[i].as_u64().expect("a number") as usize;
                let action = editor.selected().map_or(0, |place| place.action);
                let mut written = None;
                match text(0) {
                    "add" => {
                        let kind = ActionKind::ALL.into_iter().find(|k| k.id() == text(1)).expect("a kind");
                        editor.add(kind);
                    }
                    "pick" => {
                        let keycode = table.find_by_qmk_id(&format!("KC_{}", text(1))).expect("a keycode");
                        editor.pick(keycode, false, false, advance);
                    }
                    "slot" => {
                        let key = editor.actions()[action].keycodes().map_or(0, <[i64]>::len);
                        editor.press_key(Place { action, key });
                    }
                    "field" => editor.press_key(Place { action: number(1), key: number(2) }),
                    "deleteKey" => editor.delete_key(Place { action, key: number(1) }),
                    "deleteAction" => editor.delete_action(number(1)),
                    "commit" | "save" if editor.selected().is_some() => {
                        if editor.has_pending_edit() {
                            editor.commit_edit();
                        }
                    }
                    "commit" | "save" => match editor.save(unlocked) {
                        Some(MacroSaveStep::Write(write)) => written = Some(write),
                        Some(MacroSaveStep::Unlock) => unlocks += 1,
                        None => {}
                    },
                    "closeEdit" => editor.revert_edit(),
                    "editRevert" => {
                        if editor.has_pending_edit() {
                            editor.press_edit_revert();
                        }
                    }
                    "clear" => editor.press_clear(),
                    "revert" => editor.press_revert(),
                    "text" => editor.set_text(number(1), text(2)),
                    "delay" => editor.set_delay(number(1), read_delay(text(2))),
                    "textEditor" => {
                        let actions = parse_macro_input(text(1), protocol, &table).expect("macro JSON");
                        editor.update(actions);
                    }
                    "unlock" => {
                        unlocked = true;
                        written = editor.unlocked();
                    }
                    other => panic!("{other}"),
                }
                if let Some(write) = written {
                    closes += 1;
                    // The whole memory is written; React sends the macros alone.
                    let recorded = bytes(&expected["saves"][0]);
                    assert_eq!(write.buffer.len(), SIZE, "{context}");
                    let (content, rest) = write.buffer.split_at(recorded.len());
                    let content: Vec<f64> = content.iter().map(|&b| f64::from(b)).collect();
                    assert_eq!(content, recorded, "{context}");
                    assert!(rest.iter().all(|&b| b == 0), "{context}");
                    saves.push(());
                }
            }
            assert_eq!(expected["saves"].as_array().map(Vec::len), Some(saves.len()), "{context}");
            let memory = format!("Memory: {} / {SIZE} bytes", editor.macros().memory_used());
            assert_eq!(json!(memory), expected["memory"], "{context}");
            let editing = editor.selected().is_some();
            assert_eq!(json!(editing), expected["editing"], "{context}");
            // A save that was written closes the dialog, so what is offered
            // afterwards does not matter.
            if closes == 0 {
                let disabled = if editing { !editor.has_pending_edit() } else { !editor.can_save() };
                assert_eq!(json!(disabled), expected["saveDisabled"], "{context}");
                let revert = (editing && editor.is_existing_edit())
                    .then(|| json!({ "disabled": !editor.has_pending_edit() }));
                assert_eq!(json!(revert), expected["editRevert"], "{context}");
                if !editing {
                    assert_eq!(json!(editor.clear.confirming), expected["clear"], "{context}");
                    assert_eq!(json!(editor.revert.confirming), expected["revert"], "{context}");
                }
            }
            assert_eq!(rows(&editor), expected["rows"], "{context}");
            assert_eq!(json!(closes), expected["closes"], "{context}");
            assert_eq!(json!(unlocks), expected["unlocks"], "{context}");
        }
    }
}

#[test]
fn the_recorder_makes_what_react_records() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/editors-macros.json")).expect("JSON");
    let table = table(6);
    for recording in fixture["recordings"].as_array().expect("recordings") {
        let mut recorder = Recorder::default();
        let mut now = Instant::now();
        for event in recording["events"].as_array().expect("events") {
            let key = event[1].as_str().expect("a key");
            now += Duration::from_millis(event[2].as_u64().expect("a wait"));
            match event[0].as_str() {
                Some("down") => recorder.down(key, key.to_owned(), now),
                _ => recorder.up(key, &table, now),
            }
        }
        let actions = recorder.finish(&table, now);
        let made: Value = serde_json::from_str(&macro_actions_to_json(&actions, &table)).expect("macro JSON");
        assert_eq!(made, recording["actions"], "{}", recording["name"]);
    }
}

#[test]
fn macros_longer_than_the_memory_are_not_written() {
    // "abc", its 0 and the 0 of an empty macro: 5 bytes.
    let held = [97., 98., 99., 0., 0.];
    for (size, fits) in [(6, true), (5, true), (4, false)] {
        let set = MacroSet::new(&held, 2, size, 6);
        assert_eq!((set.memory_used(), set.fits()), (5, fits), "size {size}");
        let buffer = set.write().map(|write| write.buffer);
        let mut expected = vec![97, 98, 99, 0, 0];
        expected.resize(size, 0);
        assert_eq!(buffer, fits.then_some(expected), "size {size}");
    }
}

#[test]
fn a_macro_holding_what_cannot_be_shown_stays_as_it_is() {
    let table = table(6);
    // An action no keycode or text stands for, then a tap, in the first macro;
    // nothing but such an action in the second.
    let held = [1., 9., 1., 1., 4., 0., 1., 9., 0., 104., 0.];
    let mut editor = session(&table, &held, 3, SIZE, 6, 0);
    assert!(editor.locked());
    assert_eq!(editor.actions(), [MacroAction::Tap(vec![4])]);
    assert_eq!(editor.macros().locked_bytes(1), Some(vec![1, 9]));
    // Nothing but Clear changes it.
    editor.add(ActionKind::Text);
    editor.press_key(Place { action: 0, key: 0 });
    editor.delete_action(0);
    assert!(editor.locked() && editor.selected().is_none() && !editor.dirty());
    editor.set_active(2);
    editor.set_text(0, "hi");
    let Some(MacroSaveStep::Write(write)) = editor.save(true) else { panic!("a write") };
    assert_eq!(&write.buffer[..12], [1, 9, 1, 1, 4, 0, 1, 9, 0, 104, 105, 0]);
    assert_eq!(write.macros, None);
    editor.set_active(1);
    editor.press_clear();
    editor.press_clear();
    assert!(!editor.locked());
    let Some(MacroSaveStep::Write(write)) = editor.save(true) else { panic!("a write") };
    assert_eq!(&write.buffer[..11], [1, 9, 1, 1, 4, 0, 0, 104, 105, 0, 0]);
}

#[test]
fn a_change_from_outside_keeps_unsaved_actions() {
    let table = table(6);
    let mut editor = session(&table, &[97., 0., 98., 0.], 2, SIZE, 6, 0);
    editor.set_text(0, "mine");
    editor.follow(&[120., 0., 121., 0.]);
    assert_eq!(editor.actions(), [MacroAction::Text("mine".into())]);
    assert_eq!(editor.macros().actions(1), [MacroAction::Text("y".into())]);
    let Some(MacroSaveStep::Write(write)) = editor.save(true) else { panic!("a write") };
    assert_eq!(&write.buffer[..7], b"mine\0y\0");
    // Reverting now gives what the keyboard holds.
    editor.press_revert();
    editor.press_revert();
    assert_eq!(editor.actions(), [MacroAction::Text("x".into())]);
}

#[test]
fn a_keycode_a_macro_cannot_hold_is_not_picked() {
    let table = table(6);
    let mut editor = session(&table, &[0.], 1, SIZE, 1, 0);
    editor.add(ActionKind::Tap);
    let two_bytes = table.find_by_qmk_id("QK_BOOT").expect("a keycode");
    editor.pick(two_bytes, false, false, false);
    assert!(editor.refused());
    assert_eq!(editor.actions(), [MacroAction::Tap(Vec::new())]);
    let plain = table.find_by_qmk_id("KC_A").expect("a keycode");
    editor.pick(plain, false, false, false);
    assert!(!editor.refused());
    assert_eq!(editor.actions(), [MacroAction::Tap(vec![4])]);
}

#[test]
fn text_the_keyboard_cannot_type_is_named_and_blocks_the_save() {
    let table = table(6);
    let mut editor = session(&table, &[0., 0.], 2, SIZE, 6, 1);
    editor.add(ActionKind::Text);
    editor.set_text(0, "caf\u{e9} \u{e9}\u{fc}");
    let invalid = editor.macros().invalid_texts();
    assert_eq!(invalid.len(), 1);
    assert_eq!((invalid[0].index, invalid[0].characters.as_str()), (1, "\u{e9}\u{fc}"));
    assert_eq!(editor.save(true), None);
    assert_eq!(editor.macros().write(), None);
}

#[test]
fn a_delay_is_read_as_parse_int_reads_it() {
    for (text, delay) in [("", 0.), ("12.9", 12.), ("-4", 0.), ("99999", 64000.), (" 7ms", 7.), ("x1", 0.)] {
        assert_eq!(read_delay(text), delay, "{text:?}");
    }
}

#[test]
fn the_macros_of_a_file_may_grow_and_are_not_cut() {
    let set = MacroSet::new(&[97., 98., 99., 0., 0.], 2, 4, 6).of_file();
    assert!(set.fits());
    let buffer = set.write().map(|write| write.buffer);
    assert_eq!(buffer, Some(vec![97, 98, 99, 0, 0]));
}
