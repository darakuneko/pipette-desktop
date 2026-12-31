// SPDX-License-Identifier: GPL-2.0-or-later
// Applying a keyboard file, its rollback, and quitting in the middle of a
// write (useKeyboardPersistence.test.ts).

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::{Arc, Mutex};

use common::editing::*;
use common::*;
use pipette_js_json::Value;
use pipette_keyboard_data::apply::{LayoutFile, Place, SkipReason};
use pipette_keyboard_data::read_layout::read_layout_file;
use pipette_session::*;

// --- applying a file ---

/// The open keyboard's file with layer 1's first three keys replaced.
fn file_with(h: &Harness, row: [u16; 3]) -> LayoutFile {
    let keyboard = h.keyboard();
    let mut vil = keyboard.data.serialize(&keyboard.table);
    let mut keymap = vil.get("keymap").unwrap().as_object().unwrap().clone();
    for (col, code) in row.into_iter().enumerate() {
        keymap.insert(format!("1,0,{col}"), Value::Number(f64::from(code)));
    }
    vil.set("keymap", Value::Object(keymap));
    LayoutFile::from(vil)
}

fn apply(h: &mut Harness, file: LayoutFile) -> Result<Applied, ApplyError> {
    let ticket = h.on().apply_file(file);
    h.answer(ticket)
}

#[test]
fn a_file_is_written_and_clears_the_history() {
    let mut h = editing();
    h.set_key(1, 0, 0, KC_D).unwrap();
    let restored = h.snap().restore_seq;
    let file = file_with(&h, [KC_C, KC_C, KC_C]);
    let applied = apply(&mut h, file).unwrap();
    assert!(!applied.other_keyboard && !applied.unknown_protocol);
    assert_eq!(row(&h), codes([KC_C, KC_C, KC_C]));
    assert_eq!(device_row(&h), codes([KC_C, KC_C, KC_C]));
    assert_eq!(h.snap().restore_seq, restored + 1);
    assert_eq!(h.snap().history, HistoryView::default());
}

#[test]
fn a_qmk_setting_the_keyboard_lacks_is_not_sent() {
    let mut h = editing();
    let mut file = file_with(&h, [KC_A, KC_B, KC_C]);
    let mut settings = file.file.get("qmkSettings").unwrap().as_object().unwrap().clone();
    settings.insert("999", Value::Array(vec![Value::Number(1.0)]));
    file.file.set("qmkSettings", Value::Object(settings));
    h.rig.clear_log();
    let applied = apply(&mut h, file).unwrap();
    assert!(applied.skipped.iter().any(|s| s.place == Place::QmkSetting { qsid: 999 }));
    // CMD_VIAL_QMK_SETTINGS_SET
    assert!(h.rig.sent(&[0xfe, 0x0b, 0xe7, 0x03]).is_empty());
    assert!(h.keyboard().data.qmk_settings_values.get("999").is_none());
}

#[test]
fn what_the_keyboard_lacks_is_reported() {
    let mut h = editing();
    let mut file = file_with(&h, [KC_C, KC_C, KC_C]);
    let mut keymap = file.file.get("keymap").unwrap().as_object().unwrap().clone();
    keymap.insert("9,0,0", Value::Number(4.0));
    file.file.set("keymap", Value::Object(keymap));
    let applied = apply(&mut h, file).unwrap();
    assert!(
        applied
            .skipped
            .iter()
            .any(|s| s.place == Place::Key { layer: 9, row: 0, col: 0 }
                && s.reason == SkipReason::NotOnKeyboard)
    );
}

#[test]
fn a_failed_apply_puts_the_keyboard_back() {
    let mut h = editing();
    h.set_key(1, 0, 0, KC_D).unwrap();
    let restored = h.snap().restore_seq;
    let file = file_with(&h, [KC_C, KC_C, KC_C]);
    // Layer 0 has 70 keys: the failure is in the middle of layer 1.
    h.rig.fail(&[SET_KEYCODE], 71, 1);
    let error = apply(&mut h, file).unwrap_err();
    assert!(matches!(error, ApplyError::RolledBack(_)));
    assert_eq!(error.key(), "error.applyRolledBack");
    assert_eq!(row(&h), codes([KC_D, KC_B, KC_C]));
    assert_eq!(device_row(&h), codes([KC_D, KC_B, KC_C]));
    assert_eq!(h.snap().restore_seq, restored);
    assert!(h.snap().history.undo.is_some());
}

#[test]
fn a_failed_rollback_says_the_keyboard_may_be_partly_changed() {
    let mut h = editing();
    let restored = h.snap().restore_seq;
    let file = file_with(&h, [KC_D, KC_D, KC_D]);
    h.rig.fail(&[SET_KEYCODE], 71, usize::MAX);
    let error = apply(&mut h, file).unwrap_err();
    assert!(matches!(error, ApplyError::NotRolledBack(_)));
    assert_eq!(error.key(), "error.applyNotRolledBack");
    assert_eq!(row(&h), codes([KC_A, KC_B, KC_C]));
    assert_eq!(h.snap().restore_seq, restored + 1);
}

#[test]
fn an_edit_made_while_an_apply_waits_for_the_unlock_survives_its_rollback() {
    let mut h = editing();
    let ticket = h.on().lock(false);
    h.answer(ticket).unwrap();
    let file = file_with(&h, [KC_C, KC_C, KC_C]);
    let mut applying = h.on().apply_file(file);
    h.run();
    assert!(h.snap().unlock.is_some());
    h.rig.clear_log();
    let edit = h.on().set_keycode(1, key(0, 0), KC_D, None);
    h.run();
    // The keyboard ignores writes during an unlock, so the edit waits for it.
    assert!(h.rig.sent(&[SET_KEYCODE]).is_empty());
    h.rig.fail(&[SET_KEYCODE], 72, 1);
    h.finish_unlock();
    assert_eq!(h.answer(edit), Ok(()));
    let result = applying.try_take().unwrap().unwrap();
    assert!(matches!(result, Err(ApplyError::RolledBack(_))), "{result:?}");
    assert_eq!(row(&h), codes([KC_D, KC_B, KC_C]));
    assert_eq!(device_row(&h), codes([KC_D, KC_B, KC_C]));
}

#[test]
fn unplugging_at_every_step_of_an_apply_never_shows_what_was_not_written() {
    let count = {
        let mut h = editing();
        let file = file_with(&h, [KC_D, KC_D, KC_D]);
        h.rig.clear_log();
        apply(&mut h, file).unwrap();
        h.rig.log().len()
    };
    let mut h = editing();
    let file = file_with(&h, [KC_D, KC_D, KC_D]);
    for step in (0..count).step_by(23).chain([count - 1]) {
        h.rig.unplug_after(step);
        let error = apply(&mut h, file.clone()).unwrap_err();
        assert!(matches!(error, ApplyError::NotRolledBack(_)), "step {step}: {error:?}");
        assert_eq!(row(&h), codes([KC_A, KC_B, KC_C]), "step {step}");
        h.advance(1_000);
        assert_eq!(h.snap().connection, Connection::Disconnected);
        h.rig.plug();
        // The virtual keyboard keeps what landed, as a real one would.
        h.connect();
        h.unlock();
        set_keys(&mut h, layer_one(&[(0, KC_A), (1, KC_B), (2, KC_C)])).unwrap();
    }
}

#[test]
fn a_quit_lets_the_write_under_way_finish() {
    // Asked in the middle of a paste and of an apply.
    for apply_a_file in [false, true] {
        let mut h = editing();
        let file = file_with(&h, [KC_D, KC_D, KC_D]);
        let session = h.session.clone();
        let quit: Arc<Mutex<Option<Ticket<()>>>> = Arc::default();
        let asked = quit.clone();
        h.rig.on_request(move |request| {
            let mut asked = asked.lock().unwrap();
            if request[0] == SET_KEYCODE && asked.is_none() {
                *asked = Some(session.shutdown());
            }
        });
        let done: Box<dyn FnOnce() -> bool> = if apply_a_file {
            let ticket = h.on().apply_file(file);
            h.run();
            Box::new(move || ticket.wait().unwrap().is_ok())
        } else {
            let writes = layer_one(&[(0, KC_D), (1, KC_D), (2, KC_D)]);
            let ticket = h.on().set_keys(writes, SetKeysOptions::default());
            h.run();
            Box::new(move || ticket.wait().unwrap().is_ok())
        };
        assert!(done(), "{apply_a_file}");
        assert_eq!(quit.lock().unwrap().take().unwrap().wait(), Ok(()));
        assert!(!h.rig.controller().get_state().open);
        let mut late = h.on().set_layout_options(1);
        h.run();
        assert_eq!(late.try_take(), Some(Err(Closed)));
    }
}

#[test]
fn a_file_without_a_device_is_applied_to_the_screen_alone() {
    let mut h = Harness::new();
    let ticket = h
        .session
        .open_dummy(r#"{"matrix":{"rows":1,"cols":3},"layouts":{"keymap":[["0,0","0,1","0,2"]]}}"#.into());
    h.answer(ticket).unwrap();
    let file = file_with(&h, [KC_C, KC_C, KC_C]);
    apply(&mut h, file).unwrap();
    assert_eq!(row(&h), codes([KC_C, KC_C, KC_C]));
    assert!(h.rig.log().is_empty());
}

// --- before anything is written ---

/// A vial-gui file holding these macros alone.
fn macro_file(h: &Harness, macros: &str) -> LayoutFile {
    let raw = format!(r#"{{"version":1,"uid":1,"layout":[],"macro":{macros}}}"#);
    read_layout_file(&raw, Some(6), &h.keyboard().table).unwrap()
}

#[test]
fn a_file_that_cannot_be_applied_asks_for_no_unlock() {
    let mut h = Harness::connected();
    let long = format!(r#"[[["text","{}"]]]"#, "a".repeat(2_000));
    let file = macro_file(&h, &long);
    let result = apply(&mut h, file);
    assert!(matches!(result, Err(ApplyError::MacrosTooLarge(_))), "{result:?}");
    assert_eq!(result.unwrap_err().key(), "error.macrosTooLarge");
    assert!(h.snap().unlock.is_none());
}

#[test]
fn a_preview_names_what_is_left_out_and_writes_nothing() {
    let mut h = Harness::connected();
    let file = macro_file(&h, r#"[[["text","café"]]]"#);
    h.rig.clear_log();
    let ticket = h.on().preview_file(file.clone());
    let preview = h.answer(ticket).unwrap();
    assert_eq!(preview.text_left_out, [0]);
    assert!(h.rig.log().is_empty() && h.snap().unlock.is_none());
    h.unlock();
    assert_eq!(apply(&mut h, file).unwrap(), preview);
}
