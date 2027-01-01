// SPDX-License-Identifier: GPL-2.0-or-later
// Edits, undo and redo and the Key Label rewrite
// (useKeyboardSetters.*.test.ts, useKeyboardLighting.test.ts,
// use-keymap-history-actions.test.ts, use-keymap-key-swap.test.ts).

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::editing::*;
use common::*;
use indexmap::IndexMap;
use pipette_js_json::Value;
use pipette_keyboard_data::MacroAction;

use pipette_keycodes::{KeymapRewriteTable, build_keymap_rewrite_table};
use pipette_session::*;
use pipette_vial::{AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, TapDanceEntry};

#[test]
fn a_pick_is_written_shown_and_can_be_undone_and_redone() {
    let mut h = editing();
    let activity = h.snap().activity;
    h.set_key(1, 0, 0, KC_D).unwrap();
    assert_eq!(h.rig.device_key(1, 0, 0), KC_D);
    assert_eq!(h.key(1, 0, 0), i64::from(KC_D));
    assert_eq!(h.snap().activity, activity + 1);
    let top = h.snap().history.undo.clone().unwrap();
    assert_eq!(keycode_at_place(Some(&top), 1, Some(key(0, 0)), Direction::Undo), Some(i64::from(KC_A)));
    assert_eq!(keycode_at_place(Some(&top), 0, Some(key(0, 0)), Direction::Undo), None);

    assert_eq!(undo(&mut h).landed.len(), 1);
    assert_eq!(row(&h), codes([KC_A, KC_B, KC_C]));
    assert_eq!(device_row(&h), codes([KC_A, KC_B, KC_C]));
    assert_eq!(h.snap().history.undo, None);
    assert_eq!(redo(&mut h).error, None);
    assert_eq!(h.rig.device_key(1, 0, 0), KC_D);

    // An entry that is no longer on top is not applied.
    let stale = h.snap().history.undo.clone().unwrap().id;
    h.set_key(1, 0, 1, KC_D).unwrap();
    let ticket = h.on().undo(Some(stale));
    assert_eq!(h.answer(ticket).error, Some(EditError::HistoryChanged));
    assert_eq!(row(&h), codes([KC_D, KC_D, KC_C]));
    // A new edit drops the redo stack.
    undo(&mut h);
    h.set_key(1, 0, 2, KC_D).unwrap();
    assert_eq!(h.snap().history.redo, None);
}

#[test]
fn a_failed_write_changes_nothing() {
    let mut h = editing();
    h.rig.fail(&[SET_KEYCODE], 0, 1);
    assert!(matches!(h.set_key(1, 0, 0, KC_D), Err(EditError::Device(_))));
    assert_eq!(row(&h), codes([KC_A, KC_B, KC_C]));
    assert_eq!(h.snap().history.undo, None);
}

#[test]
fn writes_queue_and_an_undo_asked_after_picks_undoes_the_last() {
    let mut h = editing();
    let first = h.on().set_keycode(1, key(0, 0), KC_D, None);
    let second = h.on().set_keycode(1, key(0, 0), KC_C, None);
    let early = h.on().undo(None);
    assert_eq!(h.answer(first), Ok(()));
    assert_eq!(h.answer(second), Ok(()));
    let early = h.answer(early);
    assert_eq!((early.landed.len(), early.error), (1, None));
    assert_eq!(h.key(1, 0, 0), i64::from(KC_D));
    undo(&mut h);
    assert_eq!(h.key(1, 0, 0), i64::from(KC_A));
    assert_eq!(h.rig.device_key(1, 0, 0), KC_A);
    // With nothing left there is nothing to do.
    let mut h = editing();
    assert_eq!(undo(&mut h), BatchResult::default());
}

#[test]
fn a_paste_a_pick_and_a_swap_run_in_the_order_asked() {
    let mut h = editing();
    let paste = h.on().set_keys(layer_one(&[(0, KC_D)]), SetKeysOptions::default());
    let pick = h.on().set_keycode(1, key(0, 1), KC_A, None);
    let swap = h.on().swap_keys(1, key(0, 0), key(0, 1));
    assert_eq!(h.answer(paste), Ok(()));
    assert_eq!(h.answer(pick), Ok(()));
    assert_eq!(h.answer(swap).error, None);
    assert_eq!(row(&h), codes([KC_A, KC_D, KC_C]));
    assert_eq!(device_row(&h), codes([KC_A, KC_D, KC_C]));
}

#[test]
fn a_paste_that_fails_keeps_and_records_what_landed() {
    for failing in 0..3 {
        let mut h = editing();
        h.rig.fail(&[SET_KEYCODE], failing, 1);
        let result = set_keys(&mut h, layer_one(&[(0, KC_D), (1, KC_D), (2, KC_D)]));
        let error = result.unwrap_err();
        assert_eq!(error.applied, failing);
        assert!(matches!(error.cause, EditError::Device(_)));
        let expected: [i64; 3] =
            std::array::from_fn(|i| if i < failing { i64::from(KC_D) } else { codes([KC_A, KC_B, KC_C])[i] });
        assert_eq!(row(&h), expected);
        assert_eq!(device_row(&h), expected);
        let steps = h.snap().history.undo.clone().map(|e| e.step.changes().len()).unwrap_or(0);
        assert_eq!(steps, failing);
        // The step undoes exactly what landed.
        undo(&mut h);
        assert_eq!(row(&h), codes([KC_A, KC_B, KC_C]));
    }
}

#[test]
fn a_bulk_write_stops_when_asked_and_an_empty_one_does_nothing() {
    let mut h = editing();
    let stop = Arc::new(AtomicBool::new(true));
    let ticket = h.on().set_keys(layer_one(&[(0, KC_D)]), SetKeysOptions { record: false, stop: Some(stop) });
    assert_eq!(h.answer(ticket), Err(BulkWriteError { applied: 0, cause: EditError::Stopped }));
    assert_eq!(set_keys(&mut h, Vec::new()), Ok(()));
    assert!(h.rig.sent(&[SET_KEYCODE]).is_empty());
}

#[test]
fn a_swap_is_one_step_and_what_lands_of_it_is_kept() {
    let mut h = editing();
    let ticket = h.on().swap_keys(1, key(0, 0), key(0, 1));
    assert_eq!(h.answer(ticket).error, None);
    assert_eq!(row(&h), codes([KC_B, KC_A, KC_C]));
    undo(&mut h);
    assert_eq!(row(&h), codes([KC_A, KC_B, KC_C]));

    h.rig.fail(&[SET_KEYCODE], 1, 1);
    let ticket = h.on().swap_keys(1, key(0, 0), key(0, 2));
    let result = h.answer(ticket);
    assert_eq!(result.landed.len(), 1);
    assert!(result.error.is_some());
    assert_eq!(row(&h), codes([KC_C, KC_B, KC_C]));
    undo(&mut h);
    assert_eq!(row(&h), codes([KC_A, KC_B, KC_C]));

    // The same place, or the same keycode, writes nothing.
    h.rig.clear_log();
    let ticket = h.on().swap_keys(1, key(0, 0), key(0, 0));
    assert_eq!(h.answer(ticket), BatchResult::default());
    assert!(h.rig.sent(&[SET_KEYCODE]).is_empty());
}

#[test]
fn a_step_that_lands_in_part_empties_the_history_and_one_that_lands_nothing_stays() {
    let mut h = editing();
    set_keys(&mut h, layer_one(&[(0, KC_D), (1, KC_D)])).unwrap();
    h.rig.fail(&[SET_KEYCODE], 0, 1);
    let result = undo(&mut h);
    assert!(result.landed.is_empty() && result.error.is_some());
    assert!(h.snap().history.undo.is_some());

    h.rig.fail(&[SET_KEYCODE], 1, 1);
    let result = undo(&mut h);
    // A batch is undone last change first.
    assert_eq!(result.landed.len(), 1);
    assert_eq!(result.landed[0].slot, key(0, 1));
    assert_eq!(row(&h), codes([KC_D, KC_B, KC_C]));
    assert_eq!(h.snap().history, HistoryView::default());
}

#[test]
fn a_single_step_that_fails_can_be_retried() {
    let mut h = editing();
    h.set_key(1, 0, 0, KC_D).unwrap();
    h.rig.fail(&[SET_KEYCODE], 0, 1);
    assert!(undo(&mut h).error.is_some());
    assert_eq!(undo(&mut h).error, None);
    assert_eq!(row(&h), codes([KC_A, KC_B, KC_C]));
}

#[test]
fn the_history_keeps_as_many_steps_as_configured() {
    let setup = Setup::default();
    setup.app.put("maxKeymapHistory", Value::Number(2.0));
    let mut h = setup.start();
    h.connect();
    for code in [KC_A, KC_B, KC_C] {
        h.set_key(1, 0, 0, code).unwrap();
    }
    undo(&mut h);
    undo(&mut h);
    assert_eq!(h.snap().history.undo, None);
    assert_eq!(h.key(1, 0, 0), i64::from(KC_A));
}

#[test]
fn an_encoder_pick_is_written_and_undone() {
    let mut h = editing();
    add_encoder(&mut h);
    h.rig.clear_log();
    let slot = Slot::Encoder { index: 0, direction: 1 };
    let ticket = h.on().set_keycode(1, slot, KC_D, None);
    h.answer(ticket).unwrap();
    assert_eq!(h.keyboard().encoder(1, 0, 1), Some(i64::from(KC_D)));
    // CMD_VIAL_SET_ENCODER
    assert_eq!(h.rig.sent(&[0xfe, 0x04]).len(), 1);
    undo(&mut h);
    assert_eq!(h.keyboard().encoder(1, 0, 1), Some(0));
}

// --- batches with encoders ---

const SET_ENCODER: &[u8] = &[0xfe, 0x04];

fn encoder(direction: u8) -> Slot {
    Slot::Encoder { index: 0, direction }
}

/// The virtual keyboard's matrix with an encoder, which its own definition
/// lacks.
const ENCODER_DEFINITION: &str = r#"{"name":"Encoder","matrix":{"rows":5,"cols":14},"layouts":{"keymap":[["0,0\n\n\n\n\n\n\n\n\ne","0,1\n\n\n\n\n\n\n\n\ne","0,0","0,1","0,2"]]}}"#;

fn add_encoder(h: &mut Harness) {
    let ticket = h.on().sideload_definition(ENCODER_DEFINITION.into());
    assert_eq!(h.answer(ticket), Ok(()));
}

/// Encoder 0 of layer 1 set to A clockwise and B counterclockwise.
fn with_encoders() -> Harness {
    let mut h = editing();
    add_encoder(&mut h);
    for (direction, code) in [(0, KC_A), (1, KC_B)] {
        let ticket = h.on().set_keycode(1, encoder(direction), code, None);
        h.answer(ticket).unwrap();
    }
    h.rig.clear_log();
    h
}

fn swap(h: &mut Harness, from: Slot, to: Slot) -> BatchResult {
    let ticket = h.on().swap_keys(1, from, to);
    h.answer(ticket)
}

fn encoders(h: &Harness) -> [i64; 2] {
    [0, 1].map(|d| h.keyboard().encoder(1, 0, d).unwrap())
}

#[test]
fn a_swap_of_two_encoder_directions_writes_no_key() {
    let mut h = with_encoders();
    assert_eq!(swap(&mut h, encoder(0), encoder(1)).error, None);
    assert_eq!(encoders(&h), [KC_B, KC_A].map(i64::from));
    assert!(h.rig.sent(&[SET_KEYCODE]).is_empty());
    undo(&mut h);
    assert_eq!(encoders(&h), [KC_A, KC_B].map(i64::from));
}

#[test]
fn an_undo_of_a_key_and_an_encoder_that_lands_in_part_empties_the_history() {
    for (failing, clears) in [(&[SET_KEYCODE][..], false), (SET_ENCODER, true)] {
        let mut h = with_encoders();
        swap(&mut h, key(0, 2), encoder(0));
        h.rig.fail(failing, 0, 1);
        let result = undo(&mut h);
        assert!(result.error.is_some());
        assert_eq!(result.landed.len(), usize::from(clears), "{failing:?}");
        assert_eq!(h.snap().history == HistoryView::default(), clears);
    }
}

#[test]
fn an_undo_of_two_encoders_counts_the_one_that_landed() {
    for (skip, clears) in [(0, false), (1, true)] {
        let mut h = with_encoders();
        swap(&mut h, encoder(0), encoder(1));
        h.rig.fail(SET_ENCODER, skip, 1);
        assert!(undo(&mut h).error.is_some());
        assert_eq!(h.snap().history == HistoryView::default(), clears, "{skip}");
    }
}

#[test]
fn a_swap_putting_a_reset_keycode_on_an_encoder_asks_before_any_write() {
    let mut h = with_encoders();
    h.set_key(1, 0, 0, QK_BOOT_V6).unwrap();
    let ticket = h.on().lock(false);
    h.answer(ticket).unwrap();
    h.rig.clear_log();
    let mut ticket = h.on().swap_keys(1, key(0, 0), encoder(0));
    h.run();
    assert!(h.snap().unlock.is_some());
    assert!(h.rig.sent(&[SET_KEYCODE]).is_empty() && h.rig.sent(SET_ENCODER).is_empty());
    h.on().cancel_unlock();
    h.run();
    let result = ticket.try_take().unwrap().unwrap();
    assert_eq!(result, BatchResult { landed: Vec::new(), error: Some(EditError::UnlockCancelled) });
    assert_eq!(h.keyboard().encoder(1, 0, 0), Some(i64::from(KC_A)));
}

#[test]
fn an_undo_that_writes_a_reset_keycode_waits_for_the_unlock() {
    let mut h = editing();
    h.set_key(1, 0, 0, QK_BOOT_V6).unwrap();
    h.set_key(1, 0, 0, KC_D).unwrap();
    let ticket = h.on().lock(false);
    h.answer(ticket).unwrap();
    h.rig.clear_log();
    let mut ticket = h.on().undo(None);
    h.run();
    assert!(h.rig.sent(&[SET_KEYCODE]).is_empty());
    h.on().cancel_unlock();
    h.run();
    assert!(ticket.try_take().unwrap().unwrap().error.is_some());
    // The step stays for a retry, and a rewrite asked after it runs after it.
    let mut ticket = h.on().undo(None);
    h.run();
    let rewrite = h.on().rewrite_keymap(swap_a_b(&h));
    h.finish_unlock();
    assert!(!h.answer(rewrite).landed.is_empty());
    let undone = ticket.try_take().unwrap().unwrap();
    assert_eq!((undone.landed.len(), undone.error), (1, None));
    assert_eq!(h.key(1, 0, 0), i64::from(QK_BOOT_V6));
    assert_eq!(h.snap().history, HistoryView::default());
}

#[test]
fn a_rewrite_covers_encoders() {
    let mut h = with_encoders();
    rewrite(&mut h);
    assert_eq!(encoders(&h), [KC_B, KC_A].map(i64::from));
    assert_eq!(h.rig.sent(SET_ENCODER).len(), 2);
}

#[test]
fn a_mask_part_is_kept_with_the_step() {
    let mut h = editing();
    let ticket = h.on().set_keycode(1, key(0, 0), KC_D, Some(MaskPart::Inner));
    h.answer(ticket).unwrap();
    let top = h.snap().history.undo.clone().unwrap();
    assert_eq!(top.step.changes()[0].mask_part, Some(MaskPart::Inner));
}

// --- Key Label rewrite ---

/// A and B exchanged.
fn swap_a_b(h: &Harness) -> KeymapRewriteTable {
    let map = IndexMap::from([("KC_A".to_owned(), "b".to_owned()), ("KC_B".to_owned(), "a".to_owned())]);
    build_keymap_rewrite_table(&h.keyboard().table, &map).unwrap()
}

fn rewrite(h: &mut Harness) -> BatchResult {
    let table = swap_a_b(h);
    let ticket = h.on().rewrite_keymap(table);
    h.answer(ticket)
}

#[test]
fn a_rewrite_changes_every_matching_key_and_leaves_no_history() {
    let mut h = editing();
    h.set_key(1, 0, 2, KC_A).unwrap();
    let before = h.keyboard();
    let result = rewrite(&mut h);
    assert_eq!(result.error, None);
    assert!(result.landed.len() > 3);
    for change in &result.landed {
        assert_eq!(before.keycode_of(change.layer, change.slot), Some(change.old));
        assert_eq!(h.keyboard().keycode_of(change.layer, change.slot), Some(change.new));
    }
    assert_eq!(row(&h), codes([KC_B, KC_A, KC_B]));
    assert_eq!(h.snap().history, HistoryView::default());
}

#[test]
fn a_rewrite_that_fails_stops_and_one_that_writes_nothing_keeps_the_history() {
    let mut h = editing();
    h.set_key(1, 0, 2, KC_D).unwrap();
    h.rig.fail(&[SET_KEYCODE], 0, 1);
    let result = rewrite(&mut h);
    assert!(result.landed.is_empty() && result.error.is_some());
    assert!(h.snap().history.undo.is_some());

    h.rig.fail(&[SET_KEYCODE], 2, 1);
    let result = rewrite(&mut h);
    assert_eq!(result.landed.len(), 2);
    assert!(result.error.is_some());
    assert_eq!(h.snap().history, HistoryView::default());
}

#[test]
fn a_second_rewrite_does_nothing_while_one_runs() {
    let mut h = editing();
    let first = h.on().rewrite_keymap(swap_a_b(&h));
    let second = h.on().rewrite_keymap(swap_a_b(&h));
    assert_eq!(h.answer(second), BatchResult::default());
    assert!(!h.answer(first).landed.is_empty());
    assert!(!rewrite(&mut h).landed.is_empty());
}

// --- macros, entries, layout options, names, QMK settings, lighting ---

fn macros(h: &mut Harness, buffer: &[u8]) -> EditResult {
    let ticket = h.on().set_macros(buffer.to_vec(), None);
    h.answer(ticket)
}

fn held_macros(h: &Harness) -> Vec<u8> {
    h.keyboard().data.macro_buffer.iter().map(|&b| b as u8).collect()
}

/// The bytes of the macro write requests from offset 0.
fn macro_writes(h: &Harness) -> Vec<Vec<u8>> {
    h.rig.sent(&[SET_MACRO, 0, 0]).iter().map(|r| r[4..4 + usize::from(r[3])].to_vec()).collect()
}

#[test]
fn a_macro_write_replaces_the_buffer() {
    let mut h = editing();
    macros(&mut h, b"hi\0").unwrap();
    assert_eq!(held_macros(&h), b"hi\0");
}

#[test]
fn a_failed_macro_write_puts_the_previous_buffer_back() {
    let mut h = editing();
    let previous = held_macros(&h);
    let size = h.keyboard().data.macro_buffer_size;
    h.rig.clear_log();
    h.rig.fail(&[SET_MACRO], 0, 1);
    assert!(macros(&mut h, b"new\0").is_err());
    assert_eq!(held_macros(&h), previous);
    let writes = macro_writes(&h);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0], previous[..28]);
    assert_eq!(h.rig.sent(&[SET_MACRO]).len(), size.div_ceil(28));

    // A write-back that fails is only logged.
    h.rig.clear_log();
    h.rig.fail(&[SET_MACRO], 0, 2);
    assert!(macros(&mut h, b"new\0").is_err());
    assert_eq!(held_macros(&h), previous);
    assert!(h.rig.sent(&[SET_MACRO]).is_empty());
}

#[test]
fn a_shorter_saved_buffer_is_padded_when_written_back() {
    let mut h = editing();
    macros(&mut h, b"a\0").unwrap();
    macros(&mut h, b"b\0").unwrap();
    h.rig.clear_log();
    h.rig.fail(&[SET_MACRO], 0, 1);
    assert!(macros(&mut h, b"c\0").is_err());
    let mut expected = vec![0u8; 28];
    expected[0] = b'b';
    assert_eq!(macro_writes(&h), [expected]);
    assert_eq!(held_macros(&h), b"b\0");
}

#[test]
fn saved_macros_are_kept_as_the_keyboard_holds_them() {
    let mut h = editing();
    let parsed = vec![vec![MacroAction::Tap(vec![0, i64::from(KC_A)])]];
    let ticket = h.on().set_macros(b"a\0".to_vec(), Some(parsed));
    h.answer(ticket).unwrap();
    assert_eq!(h.keyboard().data.macros(), Some(vec![vec![MacroAction::Tap(vec![i64::from(KC_A)])]]));
}

#[test]
fn entries_are_written_and_an_index_the_keyboard_lacks_is_refused() {
    let mut h = editing();
    let tap_dance = TapDanceEntry {
        on_tap: KC_A,
        on_hold: KC_B,
        on_double_tap: KC_C,
        on_tap_hold: KC_D,
        tapping_term: 150,
    };
    let combo = ComboEntry { key1: KC_A, key2: KC_B, key3: 0, key4: 0, output: KC_C };
    let key_override =
        KeyOverrideEntry { trigger_key: KC_A, replacement_key: KC_B, enabled: true, ..Default::default() };
    let alt = AltRepeatKeyEntry { last_key: KC_A, alt_key: KC_B, enabled: true, ..Default::default() };
    for entry in [
        DynamicEntry::TapDance(tap_dance),
        DynamicEntry::Combo(combo),
        DynamicEntry::KeyOverride(key_override),
        DynamicEntry::AltRepeatKey(alt),
    ] {
        let ticket = h.on().set_entry(1, entry);
        assert_eq!(h.answer(ticket), Ok(()), "{entry:?}");
        let ticket = h.on().set_entry(32, entry);
        assert_eq!(h.answer(ticket), Err(EditError::NoSuchPlace));
    }
    let keyboard = h.keyboard();
    assert_eq!(keyboard.tap_dance(1), Some(tap_dance));
    assert_eq!(keyboard.combo(1), Some(combo));
    assert_eq!(keyboard.key_override(1), Some(key_override));
    assert_eq!(keyboard.alt_repeat_key(1), Some(alt));
    // What is shown is what the keyboard holds.
    h.disconnect();
    h.connect();
    assert_eq!(h.keyboard().tap_dance(1), Some(tap_dance));
    assert_eq!(h.keyboard().combo(1), Some(combo));
}

#[test]
fn several_entries_stop_at_the_first_that_fails() {
    let mut h = editing();
    let entry =
        DynamicEntry::TapDance(TapDanceEntry { on_tap: KC_A, tapping_term: 150, ..Default::default() });
    // CMD_VIA_VIAL_PREFIX, DYNAMIC_ENTRY_OP, TAP_DANCE_SET, index 1.
    h.rig.fail(&[0xfe, 0x0d, 0x02, 1], 0, 100);
    h.rig.clear_log();

    let ticket = h.on().set_entries(vec![(0, entry), (1, entry), (2, entry)]);
    let done = h.answer(ticket);

    assert_eq!(done.written, [0]);
    assert!(matches!(done.error, Some(EditError::Device(_))), "{done:?}");
    assert!(h.rig.sent(&[0xfe, 0x0d, 0x02, 2]).is_empty());
    assert_eq!(h.keyboard().tap_dance(0).map(|e| e.on_tap), Some(KC_A));
}

#[test]
fn layout_options_and_qmk_settings_are_written_and_read_back() {
    let mut h = editing();
    let ticket = h.on().set_layout_options(1);
    h.answer(ticket).unwrap();
    assert_eq!(h.keyboard().data.layout_options, 1.0);

    let ticket = h.on().set_qmk_setting(7, vec![0x2c, 0x01]);
    h.answer(ticket).unwrap();
    assert_eq!(h.keyboard().tapping_term_ms(), 300.0);
    let ticket = h.on().read_qmk_setting(7);
    assert_eq!(h.answer(ticket), Ok(vec![0x2c, 0x01]));
    let ticket = h.on().reset_qmk_settings();
    h.answer(ticket).unwrap();
    assert_eq!(h.keyboard().tapping_term_ms(), 200.0);
    let ticket = h.on().set_qmk_setting(0x7777, vec![1]);
    assert!(matches!(h.answer(ticket), Err(EditError::Device(_))));
}

#[test]
fn a_layer_name_is_shown_and_saved() {
    let mut h = editing();
    let ticket = h.on().set_layer_name(2, "Nav".into());
    h.answer(ticket).unwrap();
    assert_eq!(h.keyboard().layer_names(), ["", "", "Nav", ""]);
    let names = h.settings_file(UID).get("layerNames").cloned().unwrap();
    assert!(matches!(names, Value::Array(n) if n[2] == text("Nav") && n.len() == 4));
    let ticket = h.on().set_layer_name(9, "No".into());
    assert_eq!(h.answer(ticket), Err(EditError::NoSuchPlace));
    h.disconnect();
    h.connect();
    assert_eq!(h.keyboard().layer_names()[2], "Nav");
}

#[test]
fn vialrgb_brightness_is_capped_at_the_keyboards_maximum() {
    let mut h = editing();
    h.disconnect();
    h.rig.report_max_brightness(200);
    h.connect();
    let max = h.keyboard().lighting.vialrgb_max_brightness;
    assert_eq!((max, h.keyboard().lighting.vialrgb_val), (200, 128));
    for change in [
        LightingChange::VialRgbBrightness(255),
        LightingChange::VialRgbHsv { hue: 1, sat: 2, val: 255 },
        LightingChange::VialRgb { mode: 2, speed: 3, hue: 4, sat: 5, val: 255 },
    ] {
        h.rig.clear_log();
        let applied = change.applied(&h.keyboard().lighting);
        let ticket = h.on().set_lighting(change);
        h.answer(ticket).unwrap();
        assert_eq!(h.keyboard().lighting, applied, "{change:?}");
        assert_eq!(h.keyboard().lighting.vialrgb_val, max, "{change:?}");
        // CMD_VIA_LIGHTING_SET_VALUE, VIALRGB_SET_MODE
        assert_eq!(h.rig.sent(&[0x07, 0x41])[0][7], max, "{change:?}");
    }
    for change in [
        LightingChange::VialRgbMode(1),
        LightingChange::VialRgbSpeed(9),
        LightingChange::VialRgbColor { hue: 8, sat: 7 },
        LightingChange::BacklightBrightness(5),
        LightingChange::RgblightColor { hue: 3, sat: 4 },
    ] {
        let ticket = h.on().set_lighting(change);
        h.answer(ticket).unwrap();
    }
    let lighting = h.keyboard().lighting.clone();
    assert_eq!((lighting.vialrgb_mode, lighting.vialrgb_speed, lighting.vialrgb_hue), (1, 9, 8));
    assert_eq!((lighting.backlight_brightness, lighting.rgblight_hue, lighting.rgblight_sat), (5, 3, 4));
    let ticket = h.on().save_lighting();
    h.answer(ticket).unwrap();
    assert_eq!(h.rig.sent(&[0x09]).len(), 1);
}

#[test]
fn a_maximum_of_zero_sends_brightness_zero() {
    let mut h = editing();
    h.disconnect();
    h.rig.report_max_brightness(0);
    h.connect();
    let ticket = h.on().set_lighting(LightingChange::VialRgbMode(1));
    h.answer(ticket).unwrap();
    assert_eq!(h.keyboard().lighting.vialrgb_val, 0);
}

#[test]
fn a_failed_lighting_write_keeps_the_value() {
    let mut h = editing();
    let before = h.keyboard().lighting.clone();
    h.rig.fail(&[0x07], 0, 1);
    let ticket = h.on().set_lighting(LightingChange::VialRgbMode(3));
    assert!(h.answer(ticket).is_err());
    assert_eq!(h.keyboard().lighting, before);
}

// --- without a keyboard that answers ---

#[test]
fn unplugging_during_an_edit_fails_it() {
    type Edit = fn(&Harness) -> Box<dyn FnOnce(&mut Harness) -> bool>;
    fn failed<T: 'static>(ticket: Ticket<T>, ok: fn(&T) -> bool) -> Box<dyn FnOnce(&mut Harness) -> bool> {
        Box::new(move |h| !ok(&h.answer(ticket)))
    }
    let edits: [Edit; 5] = [
        |h| failed(h.on().set_keycode(1, Slot::Key { row: 0, col: 0 }, KC_D, None), Result::is_ok),
        |h| failed(h.on().set_keys(layer_one(&[(0, KC_D)]), SetKeysOptions::default()), Result::is_ok),
        |h| failed(h.on().set_macros(b"x\0".to_vec(), None), Result::is_ok),
        |h| failed(h.on().set_layout_options(1), Result::is_ok),
        |h| {
            failed(h.on().swap_keys(1, Slot::Key { row: 0, col: 0 }, Slot::Key { row: 0, col: 1 }), |r| {
                r.error.is_none()
            })
        },
    ];
    for edit in edits {
        let mut h = editing();
        let before = h.keyboard();
        h.rig.unplug();
        let check = edit(&h);
        assert!(check(&mut h));
        assert_eq!(h.keyboard().data, before.data);
        h.advance(1_000);
        assert!(h.snap().keyboard.is_none());
    }
}

#[test]
fn nothing_is_edited_without_a_keyboard() {
    let mut h = Harness::new();
    assert_eq!(h.set_key(0, 0, 0, KC_A), Err(EditError::NotConnected));
    let ticket = h.on().set_macros(vec![0], None);
    assert_eq!(h.answer(ticket), Err(EditError::NotConnected));
    let ticket = h.on().set_layer_name(0, "x".into());
    assert_eq!(h.answer(ticket), Err(EditError::NotConnected));
    assert!(h.rig.log().is_empty());
}

// --- writes that record nothing, and clearing the history ---

fn encoder_writes(keycode: u16) -> Vec<EncoderWrite> {
    [0, 1].map(|direction| EncoderWrite { layer: 1, index: 0, direction, keycode }).to_vec()
}

#[test]
fn encoder_writes_record_nothing_and_the_history_is_cleared_on_request() {
    let mut h = with_encoders();
    h.set_key(1, 0, 0, KC_D).unwrap();
    let top = h.snap().history.undo.clone();
    let ticket = h.on().set_encoders(encoder_writes(KC_C), None);
    assert_eq!(h.answer(ticket), Ok(()));
    assert_eq!(encoders(&h), [KC_C, KC_C].map(i64::from));
    assert_eq!(h.rig.sent(SET_ENCODER).len(), 2);
    assert_eq!(h.snap().history.undo, top);
    let ticket = h.on().clear_history();
    assert_eq!(h.answer(ticket), Ok(()));
    assert_eq!(h.snap().history, HistoryView::default());

    let absent = vec![EncoderWrite { layer: 1, index: 7, direction: 0, keycode: KC_A }];
    let ticket = h.on().set_encoders(absent, None);
    assert_eq!(h.answer(ticket).unwrap_err().cause, EditError::NoSuchPlace);
    let stop = Arc::new(AtomicBool::new(true));
    let ticket = h.on().set_encoders(encoder_writes(QK_BOOT_V6), Some(stop));
    assert_eq!(h.answer(ticket).unwrap_err().cause, EditError::Stopped);
}

#[test]
fn a_clear_asked_behind_a_waiting_write_runs_after_it() {
    let mut h = with_encoders();
    let ticket = h.on().lock(false);
    h.answer(ticket).unwrap();
    let mut boot = h.on().set_encoders(encoder_writes(QK_BOOT_V6), None);
    let pick = h.on().set_keycode(1, key(0, 0), KC_D, None);
    let mut clear = h.on().clear_history();
    h.run();
    assert!(boot.try_take().is_none() && clear.try_take().is_none());
    h.finish_unlock();
    assert_eq!(h.answer(pick), Ok(()));
    assert_eq!(clear.try_take(), Some(Ok(Ok(()))));
    assert_eq!(h.snap().history, HistoryView::default());
}
