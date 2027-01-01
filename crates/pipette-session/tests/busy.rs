// SPDX-License-Identifier: GPL-2.0-or-later
// A keyboard busy for a while (as with a macro), which answers late what it
// was asked meanwhile, and what else can make what is held no longer what is
// on the keyboard.

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use common::wire::Wired;
use common::*;
use pipette_session::*;

const STATUS: &[u8] = &[0xfe, 0x05];
const ID: &[u8] = &[0xfe, 0x00];
const LOCK: &[u8] = &[0xfe, 0x08];
const TAPPING_TERM: &[u8] = &[0xfe, 0x0a, 7, 0];
/// A QMK setting of bits: NKRO and the modifier swaps.
const MAGIC: u16 = 21;

fn key(row: u8, col: u8) -> Slot {
    Slot::Key { row, col }
}

fn wired(record: bool) -> Wired {
    let h = Wired::new(1);
    h.plugs[0].set_state(true, false);
    if record {
        h.files.put(
            UID,
            r#"{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true,"layerNames":[],"typingRecordEnabled":true}"#,
        );
    }
    h
}

/// The value the keyboard itself holds for `qsid`, two bytes.
fn on_keyboard(h: &Wired, qsid: u16) -> [u8; 2] {
    let [low, high] = qsid.to_le_bytes();
    let mut request = pipette_protocol::Report::default();
    request[..4].copy_from_slice(&[0xfe, 0x0a, low, high]);
    let answer = h.plugs[0].device.lock().unwrap().handle_report(&request, 0).unwrap();
    [answer[1], answer[2]]
}

/// Every key held is the key the keyboard has.
#[track_caller]
fn assert_keymap_matches(h: &Wired, what: &str) {
    let keyboard = h.keyboard();
    for layer in 0..keyboard.layers() as u8 {
        for row in 0..keyboard.rows() as u8 {
            for col in 0..keyboard.cols() as u8 {
                let held = keyboard.keycode(layer, row, col).unwrap_or(0);
                let device = h.plugs[0].key(layer.into(), row.into(), col.into());
                assert_eq!(held, i64::from(device), "{what}: key {layer},{row},{col}");
            }
        }
    }
}

fn set_key(h: &mut Wired, col: u8, keycode: u16) -> EditResult {
    let ticket = h.on().set_keycode(1, key(0, col), keycode, None);
    h.time(ticket).0
}

#[test]
fn after_a_busy_spell_nothing_is_read_written_or_recorded_wrong() {
    for record in [false, true] {
        for busy_ms in [1_000, 2_500, 4_000, 8_000, 20_000, 60_000] {
            let what = format!("record={record} busy={busy_ms}");
            let mut h = wired(record);
            h.connect();
            h.advance(3_000);
            let term = on_keyboard(&h, 7);
            let magic = on_keyboard(&h, MAGIC);

            h.plugs[0].busy.store(true, Ordering::SeqCst);
            h.advance(busy_ms);
            // An edit made meanwhile.
            assert!(set_key(&mut h, 3, KC_D).is_err(), "{what}");
            h.plugs[0].busy.store(false, Ordering::SeqCst);
            h.advance(60_000);

            assert_eq!(h.snap().connection.mode(), Some(Mode::Device), "{what}");
            assert_eq!(h.snap().recording.keystrokes, 0, "{what}: no key was pressed");
            assert_keymap_matches(&h, &what);
            let ticket = h.on().read_qmk_setting(7);
            assert_eq!(h.answer(ticket).unwrap()[..2], term, "{what}");

            let ticket = h.on().change_qmk_setting(MAGIC, vec![1, 0], vec![1, 0]);
            h.answer(ticket).unwrap();
            assert_eq!(on_keyboard(&h, MAGIC), [magic[0] | 1, magic[1]], "{what}");
            assert_eq!(set_key(&mut h, 4, KC_D), Ok(()), "{what}");
            assert_eq!(h.plugs[0].key(1, 0, 4), KC_D, "{what}");
            h.advance(2_000);
            assert_eq!(h.snap().recording.keystrokes, 0, "{what}");
        }
    }
}

/// A write sent before the keyboard was found busy is made once it is free,
/// though it was told as failed.
#[test]
fn a_write_the_keyboard_makes_late_is_shown() {
    let mut h = wired(false);
    h.connect();
    h.advance(3_000);
    h.plugs[0].busy.store(true, Ordering::SeqCst);
    assert!(set_key(&mut h, 3, KC_D).is_err());
    h.plugs[0].busy.store(false, Ordering::SeqCst);
    h.advance(60_000);
    assert_eq!(h.plugs[0].key(1, 0, 3), KC_D, "the keyboard made it");
    assert_keymap_matches(&h, "after the late write");
}

#[test]
fn a_key_held_through_a_silence_is_no_keystroke() {
    let mut h = wired(true);
    h.connect();
    h.advance(3_000);
    h.plugs[0].busy.store(true, Ordering::SeqCst);
    h.advance(1_000);
    h.plugs[0].press(2, 0, true);
    h.plugs[0].busy.store(false, Ordering::SeqCst);
    h.advance(10_000);
    h.plugs[0].press(2, 0, false);
    h.advance(100);
    assert_eq!(h.snap().recording.keystrokes, 0);
    h.plugs[0].press(2, 0, true);
    h.advance(100);
    assert_eq!(h.snap().recording.keystrokes, 1);
}

/// A value to be merged is read twice.
#[test]
fn a_setting_read_differently_twice_is_not_written() {
    let mut h = wired(false);
    h.connect();
    h.advance(3_000);
    let before = on_keyboard(&h, 7);
    h.plugs[0].clear_log();
    h.plugs[0].garble_once(TAPPING_TERM);
    let ticket = h.on().change_qmk_setting(7, vec![1, 0], vec![1, 0]);
    assert!(h.answer(ticket).is_err());
    assert!(h.plugs[0].sent(&[0xfe, 0x0b]).is_empty());
    assert_eq!(on_keyboard(&h, 7), before);
}

#[test]
fn one_wrong_id_after_a_reopening_does_not_lose_the_keyboard() {
    let mut h = wired(false);
    h.connect();
    h.advance(3_000);
    h.plugs[0].garble_once(ID);
    h.plugs[0].dead.store(true, Ordering::SeqCst);
    h.advance(10_000);
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
    assert_eq!(set_key(&mut h, 4, KC_D), Ok(()));
}

/// Another keyboard of the same model, at the same path: it has the same id.
#[test]
fn another_keymap_after_a_reopening_is_read_afresh_and_nothing_old_goes_to_it() {
    for difference in ["keymap", "macros", "layout"] {
        let mut h = wired(false);
        h.connect();
        assert_eq!(set_key(&mut h, 3, KC_D), Ok(()));
        h.advance(3_000);
        let old = h.snap();
        {
            let mut device = h.plugs[0].device.lock().unwrap();
            let state = device.state_mut();
            match difference {
                "keymap" => state.keymap[5 * 14 + 4] = 0x1d,
                "macros" => state.macro_buffer[0] ^= 1,
                _ => state.layout_options ^= 1,
            }
        }
        h.plugs[0].dead.store(true, Ordering::SeqCst);
        h.advance(10_000);
        assert_eq!(h.snap().connection.mode(), Some(Mode::Device), "{difference}");
        assert_keymap_matches(&h, difference);
        assert!(h.snap().history.undo.is_none(), "{difference}: the history of another keymap");
        h.plugs[0].clear_log();
        let ticket = h.session.on(&old).set_keycode(1, key(0, 5), KC_D, None);
        assert_eq!(h.answer(ticket), Err(EditError::ConnectionChanged), "{difference}");
        assert!(h.plugs[0].sent(&[0x05]).is_empty(), "{difference}");
    }
}

/// The same keyboard after a reopening keeps its history.
#[test]
fn a_reopening_of_the_same_keyboard_keeps_the_history() {
    let mut h = wired(false);
    h.connect();
    assert_eq!(set_key(&mut h, 3, KC_D), Ok(()));
    h.advance(3_000);
    let generation = h.snap().generation;
    h.plugs[0].dead.store(true, Ordering::SeqCst);
    h.advance(10_000);
    assert!(h.snap().history.undo.is_some());
    assert_eq!(h.snap().generation, generation);
}

/// A keyboard that started again is locked. Until it says so, the path is not
/// taken as opened again: a locked keyboard drops a macro write without saying
/// so.
#[test]
fn a_reopened_keyboard_that_does_not_tell_its_lock_is_not_taken_for_unlocked() {
    let mut h = wired(false);
    h.connect();
    h.advance(3_000);
    h.plugs[0].ignore(STATUS);
    h.plugs[0].set_state(false, false);
    h.plugs[0].dead.store(true, Ordering::SeqCst);
    h.advance(8_000);
    let ticket = h.on().set_macros(b"changed\0".to_vec(), None);
    let (result, _) = h.time(ticket);
    assert!(result.is_err(), "{result:?}");
    // Once it tells, it is locked.
    h.plugs[0].ignore(&[]);
    h.advance(60_000);
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
    assert!(!h.keyboard().unlocked());
}

/// A prompt closed because the keyboard said nothing is not one the user gave
/// up: recording asks again once the keyboard answers.
#[test]
fn recording_asks_again_once_a_keyboard_that_said_nothing_answers() {
    let mut h = wired(true);
    h.plugs[0].set_state(false, false);
    h.connect();
    assert!(h.snap().unlock.is_some());
    h.plugs[0].silent.store(true, Ordering::SeqCst);
    h.advance(10_000);
    assert!(h.snap().unlock.is_none());
    h.plugs[0].silent.store(false, Ordering::SeqCst);
    h.advance(30_000);
    assert!(h.snap().unlock.is_some(), "asked again");
    // The user's own cancel stands.
    h.on().cancel_unlock();
    h.run();
    h.advance(30_000);
    assert!(h.snap().unlock.is_none());
}

// --- what comes late besides a keycode ---

#[test]
fn a_keyboard_that_does_not_echo_is_used_again_after_a_busy_spell() {
    let mut h = Wired::new(2);
    for plug in &h.plugs {
        plug.set_state(true, false);
        plug.no_echo.store(true, Ordering::SeqCst);
    }
    h.connect();
    h.advance(3_000);
    h.plugs[0].busy.store(true, Ordering::SeqCst);
    h.advance(1_500);
    h.plugs[0].busy.store(false, Ordering::SeqCst);
    h.advance(600_000);
    assert_eq!(set_key(&mut h, 3, KC_D), Ok(()));
    h.disconnect();
    h.advance(3_000);
    for plug in [0, 1] {
        h.connect_to(plug);
        h.disconnect();
    }
}

#[test]
fn a_lock_the_keyboard_makes_late_is_shown() {
    let mut h = wired(false);
    h.connect();
    h.advance(3_000);
    h.plugs[0].busy.store(true, Ordering::SeqCst);
    let ticket = h.on().lock(false);
    assert!(h.time(ticket).0.is_err());
    h.plugs[0].busy.store(false, Ordering::SeqCst);
    h.advance(60_000);
    assert!(!h.plugs[0].state().0, "the keyboard is locked");
    assert!(!h.keyboard().unlocked(), "and shown locked");
}

/// An unlock the keyboard starts late: every other request comes back
/// unchanged, so nothing is read until it is over.
#[test]
fn nothing_is_read_during_a_sequence_started_late() {
    let mut h = Wired::new(1);
    h.connect();
    h.advance(3_000);
    let shown = h.keyboard().keycode(0, 0, 3);
    *h.plugs[0].busy_on.lock().unwrap() = vec![0xfe, 0x06];
    h.on().request_unlock(false);
    h.run();
    h.plugs[0].busy_on.lock().unwrap().clear();
    h.plugs[0].busy.store(false, Ordering::SeqCst);
    h.advance(30_000);
    assert_eq!(h.plugs[0].state(), (false, true), "the keyboard is in the sequence");
    assert_eq!(h.keyboard().keycode(0, 0, 3), shown);
}

#[test]
fn an_entry_and_a_setting_the_keyboard_takes_late_are_shown() {
    let mut h = wired(false);
    h.connect();
    h.advance(3_000);
    h.plugs[0].busy.store(true, Ordering::SeqCst);
    let combo = pipette_vial::ComboEntry { key1: 4, key2: 5, key3: 0, key4: 0, output: 6 };
    let ticket = h.on().set_entry(0, DynamicEntry::Combo(combo));
    assert!(h.time(ticket).0.is_err());
    h.plugs[0].busy.store(false, Ordering::SeqCst);
    h.advance(60_000);
    assert_eq!(h.keyboard().combo(0).map(|c| c.output), Some(6));

    h.plugs[0].busy.store(true, Ordering::SeqCst);
    let ticket = h.on().set_qmk_setting(7, vec![0x2c, 0x01]);
    assert!(h.time(ticket).0.is_err());
    h.plugs[0].busy.store(false, Ordering::SeqCst);
    h.advance(60_000);
    assert_eq!(on_keyboard(&h, 7), [0x2c, 0x01]);
    assert_eq!(h.keyboard().data.file_qmk_setting(7)[..2], [0x2c, 0x01]);
}

/// A definition loaded by hand keeps its own matrix through a reading anew.
#[test]
fn a_sideloaded_definition_stays_through_a_reading_anew() {
    for reopen in [false, true] {
        let mut h = wired(false);
        h.connect();
        let definition = pipette_js_json::stringify(h.keyboard().data.definition.as_ref().unwrap());
        let narrower = definition.replacen("\"cols\":14", "\"cols\":13", 1);
        assert_ne!(definition, narrower);
        let ticket = h.on().sideload_definition(narrower);
        assert_eq!(h.answer(ticket), Ok(()));
        h.advance(3_000);
        if reopen {
            h.plugs[0].device.lock().unwrap().state_mut().keymap[14 + 2] = 0x1d;
            h.plugs[0].dead.store(true, Ordering::SeqCst);
        } else {
            h.plugs[0].busy.store(true, Ordering::SeqCst);
            assert!(set_key(&mut h, 4, KC_D).is_err());
            h.plugs[0].busy.store(false, Ordering::SeqCst);
        }
        h.advance(60_000);
        assert_eq!(h.keyboard().cols(), 13, "reopen={reopen}");
        for col in 0..13 {
            let held = h.keyboard().keycode(0, 1, col).unwrap_or(0);
            assert_eq!(held, i64::from(h.plugs[0].key(0, 1, col.into())), "reopen={reopen} col {col}");
        }
    }
}

/// Reopened during a sequence, what is at the path is compared before anything
/// is written to it, however the sequence ends.
#[test]
fn a_keyboard_reopened_in_a_sequence_is_compared_however_it_ends() {
    for write_first in [false, true] {
        let mut h = wired(false);
        h.connect();
        assert_eq!(set_key(&mut h, 3, KC_D), Ok(()));
        h.advance(3_000);
        h.plugs[0].device.lock().unwrap().state_mut().keymap[5 * 14 + 4] = 0x1d;
        h.plugs[0].set_state(false, true);
        h.plugs[0].dead.store(true, Ordering::SeqCst);
        h.advance(10_000);
        // Started again at the same path: neither in a sequence nor locked.
        h.plugs[0].set_state(true, false);
        let untouched = h.plugs[0].key(1, 0, 5);
        if write_first {
            let ticket = h.on().set_keycode(1, key(0, 5), KC_D, None);
            assert_eq!(h.answer(ticket), Err(EditError::ConnectionChanged));
            assert_eq!(h.plugs[0].key(1, 0, 5), untouched);
        }
        h.advance(60_000);
        assert_eq!(h.keyboard().keycode(1, 0, 4), Some(0x1d), "write_first={write_first}");
        assert!(h.snap().history.undo.is_none(), "write_first={write_first}");
    }
}

/// Keys typed after the keyboard is free again are recorded at once.
#[test]
fn keys_typed_after_a_busy_spell_are_recorded_at_once() {
    for busy in [1_000, 3_000, 10_000, 30_000] {
        let mut h = wired(true);
        h.connect();
        h.advance(3_000);
        h.plugs[0].busy.store(true, Ordering::SeqCst);
        h.advance(busy);
        h.plugs[0].busy.store(false, Ordering::SeqCst);
        // The frame the polling starts again with is the new baseline.
        h.advance(100);
        for i in 0..20 {
            let before = h.snap().recording.keystrokes;
            h.plugs[0].press(2, 0, true);
            h.advance(60);
            h.plugs[0].press(2, 0, false);
            h.advance(60);
            assert_eq!(h.snap().recording.keystrokes, before + 1, "busy {busy}, key {i}");
        }
    }
}

/// A disconnect asked for while the keyboard is read anew still locks it.
#[test]
fn a_disconnect_during_a_reading_anew_locks_the_keyboard() {
    for reopen in [false, true] {
        let mut h = wired(false);
        h.connect();
        h.advance(3_000);
        let snapshot = h.snap();
        let asked: Arc<Mutex<Option<Ticket<EditResult>>>> = Arc::default();
        let (session, out) = (h.session.clone(), asked.clone());
        if reopen {
            h.plugs[0].dead.store(true, Ordering::SeqCst);
        } else {
            h.plugs[0].busy.store(true, Ordering::SeqCst);
            assert!(set_key(&mut h, 3, KC_D).is_err());
            h.plugs[0].busy.store(false, Ordering::SeqCst);
        }
        // While the macros are being read.
        *h.plugs[0].on_request.lock().unwrap() = Some((
            vec![0x0e],
            Box::new(move || *out.lock().unwrap() = Some(session.on(&snapshot).disconnect())),
        ));
        h.plugs[0].clear_log();
        h.advance(20_000);
        assert_eq!(h.snap().connection, Connection::Disconnected, "reopen={reopen}");
        assert_eq!(h.plugs[0].sent(LOCK).len(), 1, "reopen={reopen}");
        assert!(!h.plugs[0].state().0, "reopen={reopen}: locked");
    }
}

#[test]
fn a_panic_in_a_reading_anew_leaves_nothing_shown_as_being_read() {
    let mut h = wired(false);
    h.connect();
    h.advance(3_000);
    h.plugs[0].busy.store(true, Ordering::SeqCst);
    assert!(set_key(&mut h, 3, KC_D).is_err());
    h.plugs[0].busy.store(false, Ordering::SeqCst);
    *h.plugs[0].on_request.lock().unwrap() = Some((vec![0x0e], Box::new(|| panic!("in the reading"))));
    h.advance(20_000);
    assert_eq!(h.snap().connection, Connection::Disconnected);
    assert_eq!(h.snap().reading, None);
    h.connect();
    assert_eq!(h.snap().reading, None);
}
