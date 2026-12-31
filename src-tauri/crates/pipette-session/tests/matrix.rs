// SPDX-License-Identifier: GPL-2.0-or-later
// The one matrix poll: the tester, the recording and the layer indicator
// (use-matrix-tester.ts, useInputModes.ts, use-typing-recording-tray.test.tsx,
// useRecKeystrokeCounter.test.ts).

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_js_json::{Object, Value, stringify};
use pipette_session::*;

/// The matrix state request.
const MATRIX: &[u8] = &[0x02, 0x03];

const LT1_SPACE: u16 = 0x412c;
const MO1: u16 = 0x5221;

/// A connected, unlocked keyboard with keys of row 2 set up.
fn ready() -> Harness {
    let mut h = Harness::connected();
    h.unlock();
    for (layer, col, code) in [(0, 2, KC_A), (0, 3, KC_B), (0, 4, LT1_SPACE), (0, 5, MO1), (1, 2, KC_D)] {
        h.set_key(layer, 2, col, code).unwrap();
    }
    h.rig.clear_log();
    h
}

fn recording() -> Harness {
    let mut h = ready();
    h.record(true);
    h.advance(100);
    h.recorder.clear();
    h
}

fn press(h: &mut Harness, col: i32, for_ms: u64) {
    h.rig.controller().press_key(2, col);
    h.advance(for_ms);
}

fn release(h: &mut Harness, col: i32) {
    h.rig.controller().release_key(2, col);
    h.advance(20);
}

fn text_of(event: &Object, key: &str) -> String {
    event.get(key).map(stringify).unwrap_or_default()
}

fn summary(events: &[Object]) -> Vec<String> {
    events
        .iter()
        .map(|e| {
            let fields = ["kind", "col", "layer", "keycode", "action"];
            fields.map(|f| text_of(e, f).replace('"', "")).join(" ")
        })
        .collect()
}

#[test]
fn nothing_is_polled_while_nothing_watches() {
    let mut h = ready();
    h.advance(2_000);
    assert!(h.rig.sent(MATRIX).is_empty());
}

#[test]
fn one_loop_polls_whatever_number_of_things_watch() {
    type Watch = fn(&mut Harness);
    let watches: [&[Watch]; 4] = [
        &[|h| h.record(true)],
        &[|h| h.on().set_matrix_tester(true)],
        &[|h| h.record(true), |h| h.on().set_typing_mode(Some(TypingMode::View))],
        &[|h| h.record(true), |h| h.on().set_matrix_tester(true)],
    ];
    for watch in watches {
        let mut h = ready();
        for start in watch {
            start(&mut h);
        }
        h.run();
        h.rig.clear_log();
        h.advance(1_000);
        // Every 20 ms from the end of the poll before.
        assert_eq!(h.rig.sent(MATRIX).len(), 50);
    }
}

#[test]
fn a_press_and_its_release_are_recorded_with_the_keyboard() {
    let mut h = recording();
    press(&mut h, 2, 100);
    release(&mut h, 2);
    let events = h.recorder.events();
    assert_eq!(summary(&events), ["matrix 2 0 4 ", "matrix-release 2 0 4 "]);
    let keyboard = events[0].get("keyboard").unwrap().as_object().unwrap();
    assert_eq!(keyboard.get("uid"), Some(&text(UID)));
    let device = h.rig.virtual_keyboard();
    assert_eq!(keyboard.get("vendorId"), Some(&Value::Number(f64::from(device.info.vendor_id))));
    assert_eq!(keyboard.get("productName"), Some(&text(&device.info.product_name)));
    assert_eq!(events[0].get("pollGapMs"), Some(&Value::Number(20.0)));
    assert_eq!(events[1].get("durationMs"), Some(&Value::Number(100.0)));
    let view = h.snap().recording;
    assert_eq!((view.recording, view.keystrokes, view.keystrokes_per_minute), (true, 1, 1));
}

#[test]
fn a_tap_hold_key_waits_for_its_release_or_the_tapping_term() {
    let mut h = recording();
    press(&mut h, 4, 60);
    press(&mut h, 2, 40);
    // The later press waits behind the unclassified one.
    assert!(h.recorder.events().is_empty());
    release(&mut h, 4);
    let kinds = summary(&h.recorder.events());
    assert_eq!(&kinds[..2], ["matrix 4 0 16684 tap", "matrix 2 1 7 "]);
    release(&mut h, 2);

    h.recorder.clear();
    press(&mut h, 4, 190);
    assert!(h.recorder.events().is_empty());
    h.advance(30);
    assert_eq!(summary(&h.recorder.events()), ["matrix 4 0 16684 hold"]);
}

#[test]
fn a_held_layer_key_moves_the_indicator_and_the_layer_of_presses() {
    let mut h = recording();
    // Without a typing mode nothing shows the indicator, and it stays.
    press(&mut h, 5, 60);
    assert_eq!(h.snap().recording.active_layer, 0);
    release(&mut h, 5);
    h.recorder.clear();
    h.on().set_typing_mode(Some(TypingMode::View));
    h.run();
    press(&mut h, 5, 60);
    assert_eq!(h.snap().recording.active_layer, 1);
    press(&mut h, 2, 60);
    assert_eq!(summary(&h.recorder.events()), ["matrix 5 0 21025 ", "matrix 2 1 7 "]);
    release(&mut h, 2);
    release(&mut h, 5);
    assert_eq!(h.snap().recording.active_layer, 0);
    h.on().set_base_layer(2);
    h.run();
    assert_eq!(h.snap().recording.active_layer, 2);
}

#[test]
fn a_typing_view_follows_the_layers_without_recording() {
    let mut h = ready();
    h.on().set_typing_mode(Some(TypingMode::View));
    h.run();
    press(&mut h, 5, 60);
    let snap = h.snap();
    assert_eq!(snap.recording.active_layer, 1);
    assert!(snap.matrix.pressed.contains(&(2, 5)));
    assert!(h.recorder.events().is_empty());
}

#[test]
fn a_layer_held_at_disconnect_is_forgotten() {
    let mut h = ready();
    h.on().set_typing_mode(Some(TypingMode::View));
    h.run();
    press(&mut h, 5, 60);
    assert_eq!(h.snap().recording.active_layer, 1);
    h.disconnect();
    assert_eq!(h.snap().recording.active_layer, 0);
}

#[test]
fn entering_a_typing_mode_does_not_count_a_held_key_twice() {
    let mut h = recording();
    press(&mut h, 2, 60);
    h.on().set_typing_mode(Some(TypingMode::Test));
    h.advance(60);
    assert_eq!(summary(&h.recorder.events()), ["matrix 2 0 4 "]);
}

#[test]
fn the_tester_reports_a_key_already_held_on_its_first_frame() {
    let mut h = ready();
    h.rig.controller().press_key(2, 2);
    h.on().set_matrix_tester(true);
    h.run();
    assert!(h.snap().matrix.ever_pressed.contains(&(2, 2)));
}

#[test]
fn turning_recording_off_emits_what_waits_and_flushes() {
    let mut h = recording();
    press(&mut h, 4, 40);
    h.record(false);
    let calls = h.recorder.calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(matches!(&calls[0], Recorded::Event(e) if stringify(e).contains("\"hold\"")));
    assert_eq!(calls[1], Recorded::Flush(UID.into()));
    h.recorder.clear();
    release(&mut h, 4);
    assert!(h.recorder.calls().is_empty());
    assert!(!h.snap().recording.recording);
    // Leaving afterwards flushes nothing more.
    h.disconnect();
    assert!(h.recorder.calls().is_empty());
}

#[test]
fn leaving_flushes_and_the_count_restarts_on_reconnect() {
    for how in 0..3 {
        let mut h = recording();
        press(&mut h, 4, 40);
        match how {
            0 => h.disconnect(),
            1 => {
                h.rig.unplug();
                h.advance(1_000);
            }
            _ => {
                let quit = h.session.shutdown();
                h.answer(quit);
            }
        }
        assert_eq!(h.recorder.flushes(), [UID], "{how}");
        let events = summary(&h.recorder.events());
        assert_eq!(events, ["matrix 4 0 16684 hold"], "{how}");
        assert!(!h.snap().recording.recording);
        if how < 2 {
            h.rig.plug();
            h.rig.controller().release_all();
            h.connect();
            assert!(h.snap().recording.recording);
            assert_eq!(h.snap().recording.keystrokes, 0);
        }
    }
}

#[test]
fn a_keymap_change_emits_what_waits_and_forgets_the_held_keys() {
    let mut h = recording();
    press(&mut h, 4, 40);
    h.set_key(0, 2, 3, KC_C).unwrap();
    assert_eq!(summary(&h.recorder.events()), ["matrix 4 0 16684 hold"]);
    assert!(h.recorder.flushes().is_empty());
}

#[test]
fn a_keymap_snapshot_is_saved_when_recording_or_a_typing_mode_comes_on() {
    let mut h = ready();
    h.record(true);
    h.record(true);
    h.set_key(0, 2, 2, KC_C).unwrap();
    let snapshots = h.recorder.snapshots();
    assert_eq!(snapshots.len(), 1);
    let snapshot = snapshots[0].as_object().unwrap();
    assert_eq!(snapshot.get("uid"), Some(&text(UID)));
    assert_eq!(snapshot.get("layers"), Some(&Value::Number(4.0)));
    assert!(stringify(&snapshots[0]).contains("\"KC_A\""));

    h.record(false);
    h.on().set_typing_mode(Some(TypingMode::Test));
    h.run();
    assert_eq!(h.recorder.snapshots().len(), 2);
    assert!(!h.snap().recording.recording);
    // Already on for this keyboard.
    h.record(true);
    assert_eq!(h.recorder.snapshots().len(), 2);
    // Another connection saves its own.
    h.disconnect();
    h.connect();
    assert_eq!(h.recorder.snapshots().len(), 3);
}

#[test]
fn the_tester_shows_the_keys_and_records_nothing() {
    let mut h = recording();
    h.on().set_matrix_tester(true);
    h.run();
    press(&mut h, 2, 40);
    press(&mut h, 3, 40);
    let matrix = h.snap().matrix.clone();
    assert!(matrix.tester);
    assert_eq!(matrix.pressed.iter().copied().collect::<Vec<_>>(), [(2, 2), (2, 3)]);
    release(&mut h, 2);
    release(&mut h, 3);
    let matrix = h.snap().matrix.clone();
    assert!(matrix.pressed.is_empty());
    assert_eq!(matrix.ever_pressed.len(), 2);
    assert!(h.recorder.events().is_empty());
    h.on().set_matrix_tester(false);
    h.run();
    assert!(h.snap().matrix.ever_pressed.is_empty());
    // Back to recording, without events for what the tester saw.
    h.advance(400);
    assert!(h.recorder.events().is_empty());
}

#[test]
fn the_tester_and_a_typing_test_ask_for_the_unlock_and_end_with_a_lock() {
    for typing in [false, true] {
        let mut h = Harness::connected();
        if typing {
            h.on().set_typing_mode(Some(TypingMode::Test));
        } else {
            h.on().set_matrix_tester(true);
        }
        h.run();
        assert!(h.snap().unlock.is_some());
        assert_eq!(h.snap().matrix.as_ref(), &MatrixView::default());
        h.finish_unlock();
        let matrix = h.snap().matrix.clone();
        assert_eq!((matrix.tester, matrix.typing.is_some()), (!typing, typing));
        let ticket = h.on().lock(false);
        assert_eq!(h.answer(ticket), Ok(()));
        assert_eq!(h.snap().matrix.as_ref(), &MatrixView::default());
        h.rig.clear_log();
        h.advance(500);
        assert!(h.rig.sent(MATRIX).is_empty());
    }
}

#[test]
fn a_failed_poll_is_skipped_and_the_gap_is_no_sample() {
    let mut h = recording();
    h.rig.fail(MATRIX, 0, 4);
    let (clock, mut slow) = (h.clock.clone(), 4);
    h.rig.on_request(move |request| {
        if request.starts_with(MATRIX) && slow > 0 {
            slow -= 1;
            clock.advance(60);
        }
    });
    press(&mut h, 2, 500);
    let events = h.recorder.events();
    assert_eq!(events.len(), 1);
    // After 200 ms without a frame there is no gap or overlap to report.
    assert_eq!(events[0].get("pollGapMs"), None);
    assert_eq!(events[0].get("overlap"), None);
}

#[test]
fn unplugging_while_the_matrix_is_polled_ends_the_connection() {
    let mut h = recording();
    press(&mut h, 2, 40);
    h.rig.unplug();
    h.advance(1_000);
    let snap = h.snap();
    assert_eq!(snap.connection, Connection::Disconnected);
    assert_eq!(snap.matrix.as_ref(), &MatrixView::default());
    // A press never released reports no duration.
    assert_eq!(summary(&h.recorder.events()), ["matrix 2 0 4 "]);
    assert_eq!(h.recorder.flushes(), [UID]);
    h.rig.clear_log();
    h.advance(1_000);
    assert!(h.rig.sent(MATRIX).is_empty());
}

#[test]
fn the_keystroke_counter_keeps_a_rolling_minute() {
    let mut counter = KeystrokeCounter::default();
    counter.increment(1_000);
    counter.increment(30_000);
    assert_eq!((counter.count(), counter.kpm(30_000)), (2, 2));
    assert_eq!(counter.kpm(61_000), 2);
    assert_eq!(counter.kpm(61_001), 1);
    assert_eq!((counter.kpm(90_001), counter.count()), (0, 2));
    counter.reset();
    assert_eq!(counter.count(), 0);
}
