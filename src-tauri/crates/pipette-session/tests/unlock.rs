// SPDX-License-Identifier: GPL-2.0-or-later
// The unlock sequence, when it is asked for, and the locks
// (useKeyboardSetters.bootGuard.test.ts, use-typing-recording-tray.test.tsx,
// useAutoLock.test.ts, useDeviceLifecycle.test.ts).

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::*;
use pipette_js_json::Value;
use pipette_session::*;
use pipette_vial::DynamicEntryCounts;

const POLL: &[u8] = &[0xfe, 0x07];
const START: &[u8] = &[0xfe, 0x06];
const STATUS: &[u8] = &[0xfe, 0x05];
const SET_KEYCODE: &[u8] = &[0x05];

const MINUTE: u64 = 60_000;

fn key(row: u8, col: u8) -> Slot {
    Slot::Key { row, col }
}

fn pick(h: &mut Harness, keycode: u16) -> Ticket<EditResult> {
    let ticket = h.on().set_keycode(1, key(0, 0), keycode, None);
    h.run();
    ticket
}

#[test]
fn a_reset_keycode_waits_for_the_unlock() {
    let mut h = Harness::connected();
    let mut ticket = pick(&mut h, QK_BOOT_V6);
    assert_eq!(ticket.try_take(), None);
    assert!(h.rig.sent(SET_KEYCODE).is_empty());
    let prompt = h.snap().unlock.clone().unwrap();
    assert_eq!(prompt.keys, [(0, 0), (0, 1)]);
    assert_eq!((prompt.progress, prompt.total, prompt.macro_warning), (0, 0, false));
    h.finish_unlock();
    assert_eq!(ticket.try_take(), Some(Ok(Ok(()))));
    assert_eq!(h.rig.device_key(1, 0, 0), QK_BOOT_V6);
    assert_eq!(h.key(1, 0, 0), i64::from(QK_BOOT_V6));
}

#[test]
fn other_keycodes_and_an_unlocked_keyboard_do_not_ask() {
    let mut h = Harness::connected();
    assert_eq!(h.set_key(1, 0, 0, KC_A), Ok(()));
    assert!(h.snap().unlock.is_none());
    h.unlock();
    assert_eq!(h.set_key(1, 0, 0, QK_BOOT_V6), Ok(()));
    assert!(h.snap().unlock.is_none());
}

#[test]
fn a_bulk_write_with_a_reset_keycode_waits_before_anything_is_written() {
    let mut h = Harness::connected();
    let writes = [KC_A, QK_BOOT_V6]
        .iter()
        .enumerate()
        .map(|(col, &keycode)| KeyWrite { layer: 1, row: 0, col: col as u8, keycode })
        .collect();
    let mut ticket = h.on().set_keys(writes, SetKeysOptions::default());
    h.run();
    assert!(h.rig.sent(SET_KEYCODE).is_empty());
    h.on().cancel_unlock();
    h.run();
    assert_eq!(
        ticket.try_take(),
        Some(Ok(Err(BulkWriteError { applied: 0, cause: EditError::UnlockCancelled })))
    );
    assert!(h.rig.sent(SET_KEYCODE).is_empty());
    assert!(h.snap().unlock.is_none());
}

#[test]
fn the_prompt_polls_every_200_ms_and_shows_progress() {
    let mut h = Harness::connected();
    h.rig.clear_log();
    h.on().request_unlock(true);
    h.run();
    assert_eq!(h.rig.sent(START).len(), 1);
    assert!(h.rig.sent(POLL).is_empty());
    assert!(h.snap().unlock.as_ref().unwrap().macro_warning);
    h.advance(199);
    assert!(h.rig.sent(POLL).is_empty());
    h.advance(1);
    assert_eq!(h.rig.sent(POLL).len(), 1);
    h.rig.controller().set_unlock_counter_max(10);
    h.rig.controller().hold_keys(&[(0, 0), (0, 1)]);
    h.advance(600);
    let prompt = h.snap().unlock.clone().unwrap();
    assert!(prompt.total > 0 && prompt.progress > 0, "{prompt:?}");
    // The device list is not enumerated meanwhile, and asking again is no new
    // sequence.
    h.rig.controller().release_all();
    h.on().request_unlock(false);
    h.advance(3_000);
    assert_eq!(h.rig.sent(START).len(), 1);
    assert_eq!(h.rig.sent(POLL).len(), 19);
    assert!(h.rig.sent(&[0x02, 0x03]).is_empty());
}

#[test]
fn writes_run_in_the_order_asked_whether_or_not_they_need_the_unlock() {
    let mut h = Harness::connected();
    let mut boot = pick(&mut h, QK_BOOT_V6);
    h.rig.clear_log();
    let mut lighting = h.on().set_lighting(LightingChange::VialRgbMode(1));
    let mut after = h.on().set_keycode(1, key(0, 0), KC_D, None);
    h.run();
    assert!(lighting.try_take().is_none() && after.try_take().is_none());
    assert!(h.rig.sent(&[0x07]).is_empty());
    h.finish_unlock();
    assert_eq!(boot.try_take(), Some(Ok(Ok(()))));
    assert_eq!(lighting.try_take(), Some(Ok(Ok(()))));
    assert_eq!(after.try_take(), Some(Ok(Ok(()))));
    let order: Vec<u8> = h.rig.log().iter().map(|r| r[0]).filter(|&c| c == 0x05 || c == 0x07).collect();
    assert_eq!(order, [0x05, 0x07, 0x05]);
    assert_eq!(h.rig.device_key(1, 0, 0), KC_D);
}

#[test]
fn a_write_given_up_while_it_waits_is_not_made_and_the_prompt_stays() {
    let mut h = Harness::connected();
    let stop = Arc::new(AtomicBool::new(false));
    let mut given_up = h.on().until(Arc::clone(&stop)).set_keycode(1, key(0, 0), QK_BOOT_V6, None);
    let mut kept = h.on().set_keycode(1, key(0, 1), KC_D, None);
    h.run();
    assert!(h.snap().unlock.is_some());

    stop.store(true, Ordering::SeqCst);
    h.run();
    // Only the unlock or the keyboard ends the sequence.
    assert!(h.snap().unlock.is_some());
    assert!(given_up.try_take().is_none());

    h.finish_unlock();
    assert_eq!(given_up.try_take(), Some(Ok(Err(EditError::Stopped))));
    assert_eq!(kept.try_take(), Some(Ok(Ok(()))));
    assert_ne!(h.rig.device_key(1, 0, 0), QK_BOOT_V6);
    assert_eq!(h.rig.device_key(1, 0, 1), KC_D);
}

#[test]
fn a_write_given_up_before_its_turn_asks_for_no_unlock() {
    let mut h = Harness::connected();
    let stop = Arc::new(AtomicBool::new(true));
    let ticket = h.on().until(stop).set_keycode(1, key(0, 0), QK_BOOT_V6, None);
    assert_eq!(h.answer(ticket), Err(EditError::Stopped));
    assert!(h.snap().unlock.is_none());
    assert_eq!(starts_sent(&h), 0);
}

#[test]
fn after_a_cancelled_unlock_the_next_write_asks_again() {
    let mut h = Harness::connected();
    let mut boot = pick(&mut h, QK_BOOT_V6);
    let mut held = h.on().set_layout_options(1);
    h.on().cancel_unlock();
    h.run();
    assert_eq!(boot.try_take(), Some(Ok(Err(EditError::UnlockCancelled))));
    assert_eq!(held.try_take(), Some(Ok(Err(EditError::UnlockCancelled))));
    assert!(h.rig.sent(&[0x03]).is_empty());
    // The keyboard is still in the sequence and would ignore a plain write.
    let lock = h.on().lock(false);
    assert_eq!(h.answer(lock), Ok(()));
    let mut ticket = pick(&mut h, KC_A);
    assert!(ticket.try_take().is_none() && h.rig.sent(SET_KEYCODE).is_empty());
    // The sequence still runs, so it is taken up and not started again.
    assert!(h.snap().unlock.is_some());
    assert_eq!(starts_sent(&h), 1);
    h.finish_unlock();
    assert_eq!(ticket.try_take(), Some(Ok(Ok(()))));
    assert_eq!(h.rig.device_key(1, 0, 0), KC_A);
}

fn starts_sent(h: &Harness) -> usize {
    h.rig.sent(START).len()
}

#[test]
fn a_status_that_cannot_be_read_before_the_start_fails_what_waits() {
    let mut h = Harness::connected();
    h.rig.fail(STATUS, 0, 1);
    let mut ticket = pick(&mut h, QK_BOOT_V6);
    assert_eq!(ticket.try_take(), Some(Ok(Err(EditError::UnlockStatusUnknown))));
    assert!(h.snap().unlock.is_none() && h.rig.sent(START).is_empty());
    // A later attempt starts over.
    let ticket = pick(&mut h, QK_BOOT_V6);
    h.hold_unlock_keys();
    h.advance(1_000);
    assert_eq!(h.answer(ticket), Ok(()));
}

#[test]
fn a_finished_sequence_unlocks_without_reading_the_status_again() {
    let mut h = Harness::connected();
    let mut ticket = pick(&mut h, QK_BOOT_V6);
    h.rig.fail(STATUS, 0, usize::MAX);
    h.hold_unlock_keys();
    h.advance(1_000);
    assert_eq!(ticket.try_take(), Some(Ok(Ok(()))));
    assert!(h.keyboard().unlocked());
}

#[test]
fn an_unlocked_keyboard_of_unknown_state_is_asked_and_not_started() {
    let mut h = Harness::connected();
    h.unlock();
    // Pulled out, so nothing locks it, then read without its unlock status.
    h.rig.unplug();
    h.advance(1_000);
    h.rig.plug();
    h.rig.fail(STATUS, 0, 2);
    h.connect();
    assert!(!h.keyboard().unlock_status_known() && !h.keyboard().unlocked());
    h.rig.clear_log();
    // Unknown counts as locked, so the status is asked for again first.
    let ticket = h.on().set_macros(b"a\0".to_vec(), None);
    assert_eq!(h.answer(ticket), Ok(()));
    assert!(h.rig.sent(START).is_empty() && h.snap().unlock.is_none());
    assert!(h.keyboard().unlocked());
}

#[test]
fn a_sequence_that_cannot_start_fails_what_waits() {
    let mut h = Harness::connected();
    h.rig.fail(START, 0, 1);
    let mut ticket = pick(&mut h, QK_BOOT_V6);
    assert!(matches!(ticket.try_take(), Some(Ok(Err(EditError::Device(_))))));
    assert!(h.snap().unlock.is_none());
}

#[test]
fn five_failed_polls_in_a_row_give_the_keyboard_up() {
    let mut h = Harness::connected();
    let mut ticket = pick(&mut h, QK_BOOT_V6);
    h.rig.fail(POLL, 1, 4);
    h.advance(1_000);
    assert!(h.snap().unlock.is_some());
    h.rig.fail(POLL, 0, 5);
    h.advance(1_000);
    assert!(h.snap().unlock.is_none());
    assert_eq!(ticket.try_take(), Some(Ok(Err(EditError::UnlockCancelled))));
    assert_eq!(h.snap().connection, Connection::Disconnected);
}

#[test]
fn leaving_during_an_unlock_fails_what_waits() {
    for unplug_after in [None, Some(0), Some(1), Some(3)] {
        let mut h = Harness::connected();
        let mut ticket = pick(&mut h, QK_BOOT_V6);
        let mut held = h.on().set_layout_options(1);
        h.run();
        match unplug_after {
            None => h.disconnect(),
            Some(polls) => {
                h.hold_unlock_keys();
                h.rig.unplug_after(polls);
                h.advance(3_000);
            }
        }
        let snap = h.snap();
        assert_eq!(snap.connection, Connection::Disconnected, "{unplug_after:?}");
        assert!(snap.unlock.is_none());
        // Unplugged right after the unlock, it is the write that fails.
        let result = ticket.try_take().unwrap().unwrap();
        match unplug_after {
            Some(3) => assert!(matches!(result, Err(EditError::Device(_))), "{result:?}"),
            _ => assert_eq!(result, Err(EditError::UnlockCancelled), "{unplug_after:?}"),
        }
        assert!(matches!(held.try_take(), Some(Ok(Err(_)))), "{unplug_after:?}");
        // Nothing is left over for the next keyboard, which has started anew.
        h.rig.controller().reset();
        h.rig.plug();
        h.rig.clear_log();
        h.connect();
        h.advance(2_000);
        assert!(h.snap().unlock.is_none());
        assert!(h.rig.sent(SET_KEYCODE).is_empty());
    }
}

#[test]
fn quitting_during_an_unlock_fails_what_waits() {
    let mut h = Harness::connected();
    let mut ticket = pick(&mut h, QK_BOOT_V6);
    let quit = h.session.shutdown();
    h.answer(quit);
    assert_eq!(ticket.try_take(), Some(Ok(Err(EditError::UnlockCancelled))));
    assert!(h.rig.sent(SET_KEYCODE).is_empty());
}

#[test]
fn a_status_missed_before_the_load_of_a_keyboard_in_a_sequence_still_prompts() {
    let mut h = Harness::connected();
    h.on().request_unlock(false);
    h.run();
    h.disconnect();
    h.rig.fail(STATUS, 0, 1);
    let device = h.rig.virtual_keyboard();
    let mut ticket = h.session.connect(device);
    h.run();
    assert!(h.snap().unlock.is_some() && h.snap().keyboard.is_none());
    h.hold_unlock_keys();
    h.advance(1_000);
    assert_eq!(ticket.try_take(), Some(Ok(Ok(()))));
    assert_eq!(h.keyboard().layers(), 4);
}

#[test]
fn a_macro_write_behind_an_open_prompt_adds_its_warning() {
    let mut h = Harness::connected();
    h.on().request_unlock(false);
    h.run();
    h.on().set_macros(b"a\0".to_vec(), None);
    h.run();
    assert_eq!(h.snap().unlock.as_ref().map(|u| u.macro_warning), Some(true));
}

#[test]
fn a_lock_asked_during_the_sequence_locks_after_it() {
    let mut h = Harness::connected();
    let mut boot = pick(&mut h, QK_BOOT_V6);
    let mut lock = h.on().lock(false);
    h.run();
    assert!(lock.try_take().is_none());
    h.hold_unlock_keys();
    h.advance(1_000);
    assert_eq!(boot.try_take(), Some(Ok(Ok(()))));
    assert_eq!(lock.try_take(), Some(Ok(Ok(()))));
    assert!(!h.keyboard().unlocked());
    assert!(!h.rig.controller().get_state().unlocked);
}

#[test]
fn a_cancelled_unlock_drops_the_view_that_waited() {
    type Enter = fn(&mut Harness);
    let enters: [Enter; 2] =
        [|h| h.on().set_typing_mode(Some(TypingMode::Test)), |h| h.on().set_matrix_tester(true)];
    for enter in enters {
        let mut h = Harness::connected();
        enter(&mut h);
        h.run();
        h.on().cancel_unlock();
        h.run();
        h.unlock();
        assert!(h.snap().matrix.typing.is_none() && !h.snap().matrix.tester);
    }
}

#[test]
fn macro_and_entry_writes_of_a_locked_keyboard_ask_first() {
    let mut h = Harness::connected();
    assert_ne!(h.keyboard().dynamic_counts, DynamicEntryCounts::default());
    let mut macros = h.on().set_macros(b"a\0".to_vec(), None);
    h.run();
    assert!(macros.try_take().is_none() && h.snap().unlock.is_some());
    let combo = pipette_vial::ComboEntry { key1: KC_A, output: QK_BOOT_V6, ..Default::default() };
    let mut entry = h.on().set_entry(1, DynamicEntry::Combo(combo));
    h.finish_unlock();
    assert_eq!(macros.try_take(), Some(Ok(Ok(()))));
    assert_eq!(entry.try_take(), Some(Ok(Ok(()))));
    assert_eq!(h.keyboard().combo(1), Some(combo));
}

// --- the Lock button ---

#[test]
fn the_lock_button_locks() {
    let mut h = Harness::connected();
    h.unlock();
    let ticket = h.on().lock(false);
    assert_eq!(h.answer(ticket), Ok(()));
    assert!(!h.keyboard().unlocked());
    assert!(!h.rig.controller().get_state().unlocked);
}

#[test]
fn locking_while_recording_needs_recording_turned_off() {
    let mut h = Harness::connected();
    h.unlock();
    h.record(true);
    let ticket = h.on().lock(false);
    assert_eq!(h.answer(ticket), Err(EditError::RecordArmed));
    assert!(h.keyboard().unlocked());
    let ticket = h.on().lock(true);
    assert_eq!(h.answer(ticket), Ok(()));
    assert!(!h.keyboard().unlocked());
    assert!(!h.snap().settings.as_ref().unwrap().prefs.typing_record_enabled);
    // Recording went off first, so the gate asks for nothing.
    assert!(h.snap().unlock.is_none());
    assert_eq!(h.settings_file(UID).get("typingRecordEnabled"), Some(&Value::Bool(false)));
}

#[test]
fn an_acknowledged_lock_is_shown_whatever_can_be_read_afterwards() {
    let mut h = Harness::connected();
    h.unlock();
    h.rig.fail(STATUS, 0, usize::MAX);
    let ticket = h.on().lock(false);
    assert_eq!(h.answer(ticket), Ok(()));
    assert!(!h.keyboard().unlocked());
}

#[test]
fn a_macro_write_after_a_lock_asks_with_its_warning() {
    let mut h = Harness::connected();
    h.unlock();
    let ticket = h.on().lock(false);
    assert_eq!(h.answer(ticket), Ok(()));
    h.on().set_macros(b"a\0".to_vec(), None);
    h.run();
    assert_eq!(h.snap().unlock.as_ref().map(|u| u.macro_warning), Some(true));
}

// --- the recording gate ---

#[test]
fn recording_a_locked_keyboard_asks_once() {
    let mut h = Harness::connected();
    h.record(true);
    assert!(h.snap().unlock.is_some());
    assert_eq!(starts_sent(&h), 1);
    // Closed without an unlock: not asked again while nothing changes.
    h.on().cancel_unlock();
    h.run();
    h.patch("autoAdvance", Value::Bool(false)).unwrap();
    h.advance(3_000);
    assert!(h.snap().unlock.is_none());
    assert_eq!(starts_sent(&h), 1);
    // Off and on again asks again.
    h.record(false);
    h.record(true);
    assert!(h.snap().unlock.is_some());
}

#[test]
fn the_gate_asks_again_after_a_reconnect_and_for_another_keyboard() {
    let mut h = Harness::connected();
    h.record(true);
    h.disconnect();
    assert!(h.snap().unlock.is_none());
    // Plugged in anew, out of the sequence.
    h.rig.controller().reset();
    h.connect();
    assert!(h.snap().unlock.is_some());
    assert_eq!(starts_sent(&h), 2);

    h.disconnect();
    h.rig.controller().reset();
    h.files.put(
        OTHER_UID,
        r#"{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true,"layerNames":[],"typingRecordEnabled":true}"#,
    );
    let other = h.rig.other_keyboard();
    let ticket = h.session.connect(other);
    assert_eq!(h.answer(ticket), Ok(()));
    assert!(h.snap().unlock.is_some());
    assert_eq!(starts_sent(&h), 3);
}

#[test]
fn the_gate_needs_recording_a_known_state_and_a_connected_keyboard() {
    let mut h = Harness::connected();
    assert!(h.snap().unlock.is_none());
    h.unlock();
    h.record(true);
    assert!(h.snap().unlock.is_none());

    let mut h = Harness::new();
    let ticket = h.session.open_file(
        format!(
            r#"{{"version":2,"uid":"{UID}","keymap":{{}},"encoderLayout":{{}},"macros":[],"layoutOptions":0,"tapDance":[],"combo":[],"keyOverride":[],"altRepeatKey":[],"qmkSettings":{{}},"definition":{{"matrix":{{"rows":1,"cols":1}},"layouts":{{"keymap":[["0,0"]]}}}}}}"#
        ),
        "n".into(),
        "l".into(),
    );
    h.answer(ticket).unwrap();
    h.record(true);
    assert!(h.snap().unlock.is_none());
    assert!(!h.snap().recording.recording);
}

// --- auto lock ---

fn auto_locked(h: &Harness) -> bool {
    !h.keyboard().unlocked()
}

#[test]
fn an_unlocked_keyboard_locks_after_the_configured_time_without_edits() {
    let mut h = Harness::connected();
    h.unlock();
    h.advance(9 * MINUTE);
    assert!(!auto_locked(&h));
    // An edit restarts the time.
    h.set_key(1, 0, 0, KC_A).unwrap();
    h.advance(10 * MINUTE - 1);
    assert!(!auto_locked(&h));
    h.advance(1);
    assert!(auto_locked(&h));
    assert!(!h.rig.controller().get_state().unlocked);
}

#[test]
fn the_auto_lock_time_follows_the_setting() {
    let mut h = Harness::connected();
    h.app.put("autoLockTime", Value::Number(30.0));
    h.unlock();
    h.advance(29 * MINUTE);
    assert!(!auto_locked(&h));
    h.advance(MINUTE);
    assert!(auto_locked(&h));
}

#[test]
fn a_failed_auto_lock_is_tried_again() {
    let mut h = Harness::connected();
    h.unlock();
    h.rig.fail(&[0xfe, 0x08], 0, 1);
    h.advance(10 * MINUTE);
    assert!(!auto_locked(&h));
    h.advance(MINUTE);
    assert!(auto_locked(&h));
    assert!(!h.rig.controller().get_state().unlocked);
}

#[test]
fn the_tester_typing_and_recording_suspend_the_auto_lock() {
    type Toggle = fn(&mut Harness, bool);
    let toggles: [Toggle; 4] = [
        |h, on| h.record(on),
        |h, on| h.on().set_matrix_tester(on),
        |h, on| h.on().set_typing_mode(on.then_some(TypingMode::Test)),
        |h, on| h.on().set_typing_mode(on.then_some(TypingMode::View)),
    ];
    for toggle in toggles {
        let mut h = Harness::connected();
        h.unlock();
        toggle(&mut h, true);
        h.run();
        h.advance(11 * MINUTE);
        assert!(!auto_locked(&h));
        // The time starts again once it is off.
        toggle(&mut h, false);
        h.run();
        h.advance(10 * MINUTE - 1);
        assert!(!auto_locked(&h));
        h.advance(1);
        assert!(auto_locked(&h));
    }
}
