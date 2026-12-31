// SPDX-License-Identifier: GPL-2.0-or-later
//! Edits that overlap, a lock while recording, a quit that takes long and
//! what redraws.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::TestAppContext;
use pipette_js_json::Value;
use pipette_services::shutdown::PENDING_MARKER_FILE;
use pipette_session::Slot;
use pipette_ui::keyboard::ClickModifiers;
use pipette_ui::state::{app_state, has_failed, is_quitting, quit_finished, request_quit, window_failed};

use crate::rig::{Rig, start, start_without_window};

/// Whether a write is still waiting for the keyboard's answer.
fn writing(cx: &mut TestAppContext) -> bool {
    !cx.update(|cx| app_state(cx).editor.read(cx).settled())
}

/// Picks the source keycodes `KC_A`, `KC_B` and `KC_C` to paste.
fn pick_three(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            let order = [0x04, 0x05, 0x06];
            editor.picked_click(0, &order, ClickModifiers::default(), cx);
            editor.picked_click(2, &order, ClickModifiers { shift: true, ctrl: false }, cx);
        });
    });
}

fn keycode_writes(rig: &Rig) -> usize {
    rig.plug.taken().iter().filter(|report| report[0] == 0x05).count()
}

#[gpui_kit::test]
fn a_paste_being_written_lets_no_other_write_in(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    pick_three(cx);
    rig.frame(cx);
    let second_row = rig.plug.key(0, 3, 1);
    rig.plug.taken();
    // No write is answered until everything below was asked for, so that the
    // paste is under way for all of it however long that takes.
    rig.plug.hold_writes(true);
    rig.click_key(cx, 1, 1);
    // A second click, a double click's second, a swap and an undo.
    rig.click_key(cx, 3, 1);
    rig.click_key(cx, 1, 1);
    rig.drag_keys(cx, (2, 1), (2, 2));
    rig.press(cx, "secondary-z");
    // Told after the writes are let go: a failure must not leave them held.
    let pasting = writing(cx);
    rig.plug.hold_writes(false);
    rig.settled(cx);
    assert!(pasting, "the paste was still being written");
    assert_eq!(keycode_writes(&rig), 3);
    assert_eq!([1, 2, 3].map(|col| rig.plug.key(0, 1, col)), [0x04, 0x05, 0x06]);
    assert_eq!(rig.plug.key(0, 3, 1), second_row);

    // Once it is answered the editor writes again.
    rig.wait(cx, "the undo step", |rig, cx| rig.snapshot(cx).history.undo.is_some());
    rig.press(cx, "secondary-z");
    rig.wait(cx, "the undo", |rig, _| rig.plug.key(0, 1, 1) != 0x04);
}

#[gpui_kit::test]
fn a_keycode_waits_for_a_paste(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    pick_three(cx);
    rig.plug.hold_writes(true);
    rig.click_key(cx, 1, 1);
    rig.click_key(cx, 3, 5);
    let before = rig.plug.key(0, 3, 5);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.open_popover(Slot::Key { row: 3, col: 5 }, false, cx);
            editor.assign(0x1d, cx);
        });
    });
    let pasting = writing(cx);
    rig.plug.hold_writes(false);
    rig.settled(cx);
    assert!(pasting, "the paste was still being written");
    assert_eq!(rig.plug.key(0, 3, 5), before);
}

#[gpui_kit::test]
fn two_layout_options_changed_at_once_both_stay(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.plug.with_layout_options();
    rig.connect(cx);
    rig.click(cx, "menu-button");
    rig.plug.set_delay(Duration::from_millis(30));
    rig.click(cx, ("layout-check", 0usize));
    rig.click(cx, ("layout-check", 1usize));
    // The panel shows both before the keyboard has answered.
    assert_eq!(rig.find(cx, ("layout-check", 0usize)).checked(), Some(true));
    rig.settled(cx);
    rig.plug.set_delay(Duration::ZERO);
    rig.wait(cx, "both options", |rig, cx| {
        let shown = rig.snapshot(cx).keyboard.as_ref().unwrap().data.layout_options;
        rig.plug.layout_options() == 0b1100 && shown == 12.
    });
    assert_eq!(rig.find(cx, ("layout-check", 0usize)).checked(), Some(true));
    assert_eq!(rig.find(cx, ("layout-check", 1usize)).checked(), Some(true));
}

fn record_and_unlock(rig: &Rig, cx: &mut TestAppContext) -> String {
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    rig.record(cx, &uid);
    uid
}

#[gpui_kit::test]
fn locking_while_recording_asks_and_stops_the_recording(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    record_and_unlock(&rig, cx);
    rig.open_settings(cx);
    rig.click(cx, "lock-button");
    assert!(rig.exists(cx, "lock-rec-confirm"));
    rig.click(cx, "lock-rec-confirm-cancel");
    assert!(!rig.exists(cx, "lock-rec-confirm"));
    assert!(rig.plug.unlocked());
    assert!(rig.snapshot(cx).recording.recording);

    // The panel is still open behind it, as in the app.
    rig.click(cx, "lock-button");
    rig.click(cx, "lock-rec-confirm-confirm");
    rig.wait(cx, "the lock", |rig, cx| !rig.plug.unlocked() && !rig.snapshot(cx).recording.recording);
    assert!(!rig.exists(cx, "lock-rec-confirm"));
    assert!(!rig.exists(cx, "unlock-dialog"));
}

/// A write the keyboard holds up for longer than the quit's deadline.
#[gpui_kit::test]
fn a_session_that_does_not_end_is_named_and_the_quit_ends(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    cx.update(|cx| app_state(cx).backend().set_quit_deadline(Duration::from_millis(500)));
    rig.plug.set_delay(Duration::from_secs(4));
    rig.drag_keys(cx, (0, 0), (0, 1));
    let started = Instant::now();
    cx.update(request_quit);
    // The window is no longer usable.
    rig.frame(cx);
    assert!(rig.exists(cx, "quitting"));
    assert!(!rig.exists(cx, "keymap-row"));
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
    assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    let marker = std::fs::read_to_string(rig.user_data().join(PENDING_MARKER_FILE)).unwrap();
    assert!(marker.contains("keyboardSession"), "{marker}");
    rig.plug.set_delay(Duration::ZERO);
}

#[gpui_kit::test]
fn an_end_by_the_system_during_a_quit_writes_the_marker(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    cx.update(|cx| app_state(cx).backend().set_quit_deadline(Duration::from_secs(2)));
    rig.plug.set_delay(Duration::from_secs(4));
    rig.drag_keys(cx, (0, 0), (0, 1));
    cx.update(request_quit);
    cx.update(pipette_ui::state::ending);
    let marker = std::fs::read_to_string(rig.user_data().join(PENDING_MARKER_FILE)).unwrap();
    assert!(marker.contains("\"interrupted\":true") && marker.contains("keyboardSession"), "{marker}");
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
    rig.plug.set_delay(Duration::ZERO);
}

#[gpui_kit::test]
fn keystrokes_of_a_recording_do_not_redraw_the_keymap(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    record_and_unlock(&rig, cx);
    let (pane, board) = rig.keymap(cx);
    let redraws = Rc::new(Cell::new(0));
    let _observed = cx.update(|cx| {
        let (a, b) = (Rc::clone(&redraws), Rc::clone(&redraws));
        [
            cx.observe(&pane, move |_, _| a.set(a.get() + 1)),
            cx.observe(&board, move |_, _| b.set(b.get() + 1)),
        ]
    });
    for col in 0..4 {
        rig.tap(cx, 1, col);
    }
    assert!(rig.snapshot(cx).recording.keystrokes >= 4);
    assert_eq!(redraws.get(), 0);
    // A change of what is drawn still redraws.
    rig.click(cx, ("layer-num", 1usize));
    assert!(redraws.get() > 0);
}

#[gpui_kit::test]
fn the_editor_keeps_its_zoom_whatever_view_is_stored(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    let patch = |cx: &mut TestAppContext, key: &str, value: Value| {
        let (uid, key) = (uid.clone(), key.to_owned());
        cx.update(|cx| {
            let session = app_state(cx).session.read(cx).handle().clone();
            let mut patch = pipette_js_json::Object::new();
            patch.insert(key.as_str(), value);
            drop(session.patch_settings(&uid, patch));
        });
    };
    patch(cx, "keyEditorZoom", Value::Number(130.));
    rig.wait(cx, "the zoom", |_, cx| cx.update(|cx| pipette_ui::zoom::zoom_factor(cx)) == 130);
    patch(cx, "viewMode", Value::from("typingTest"));
    rig.wait(cx, "the view mode", |rig, cx| {
        rig.snapshot(cx).settings.as_ref().is_some_and(|s| s.prefs.view_mode == "typingTest")
    });
    assert_eq!(cx.update(|cx| pipette_ui::zoom::zoom_factor(cx)), 130);
}

#[gpui_kit::test]
fn a_window_that_cannot_open_quits_with_a_failure(cx: &mut TestAppContext) {
    let rig = start_without_window(cx);
    cx.update(|cx| window_failed("no surface", cx));
    assert!(cx.update(|cx| is_quitting(cx) && has_failed(cx)));
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
}
