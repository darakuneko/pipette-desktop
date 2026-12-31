// SPDX-License-Identifier: GPL-2.0-or-later
//! A lost keyboard, closing and opening the window, and quitting.

use std::path::Path;
use std::sync::{Arc, Mutex};

use gpui_kit::{AppContext as _, ElementId, Keystroke, TestAppContext, VisualTestContext};
use pipette_session::Connection;
use pipette_ui::state::os::TrayEvent;
use pipette_ui::state::{
    FailureNotice, Inbound, app_state, failure_told, has_failed, is_quitting, quit_finished, request_quit,
    window_failed,
};

use crate::os::Answer;
use crate::rig::{Rig, start, start_as_program, start_in, start_without_window};

fn disconnected(rig: &Rig, cx: &mut TestAppContext) -> bool {
    matches!(rig.snapshot(cx).connection, Connection::Disconnected)
}

#[gpui_kit::test]
fn a_lost_keyboard_goes_back_to_the_list_and_reconnects(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click(cx, ("layer-num", 1usize));
    rig.plug.unplug();
    rig.wait(cx, "the loss", |rig, cx| disconnected(rig, cx) && rig.exists(cx, "no-device-message"));
    assert!(!rig.exists(cx, "status-bar"));

    rig.plug.plug_in();
    rig.connect(cx);
    assert_eq!(cx.update(|cx| app_state(cx).editor.read(cx).layer()), 0);
    assert_eq!(rig.label(cx, "layer-label"), "Layer 0");
}

/// Every analytics day file under `dir`.
fn day_files(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            day_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            found.push(path);
        }
    }
}

#[gpui_kit::test]
fn closing_the_window_keeps_the_edit_and_the_recording(cx: &mut TestAppContext) {
    let mut rig = start(cx, r#"{"trayResident": true}"#);
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    rig.record(cx, &uid);
    rig.click(cx, ("layer-num", 2usize));
    rig.drag_keys(cx, (0, 0), (0, 1));
    rig.wait(cx, "the swap", |rig, _| rig.plug.key(2, 0, 0) != rig.plug.key(0, 0, 0));
    rig.settled(cx);

    rig.close_window(cx);
    assert!(!rig.has_window());
    assert!(!cx.update(|cx| is_quitting(cx)));
    rig.tap(cx, 1, 1);
    assert!(rig.snapshot(cx).recording.recording);

    rig.open_window(cx);
    rig.wait(cx, "the keymap", |rig, cx| rig.exists(cx, "primary-pane"));
    assert_eq!(rig.label(cx, "layer-label"), "Layer 2");
    assert!(rig.snapshot(cx).history.undo.is_some());
    assert!(rig.snapshot(cx).recording.recording);
    assert!(rig.exists(cx, "recording-status"));
    let config = std::fs::read_to_string(rig.user_data().join("config.json")).unwrap();
    assert!(config.contains("\"windowState\""), "{config}");
}

#[gpui_kit::test]
fn quitting_writes_everything_to_disk(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    rig.record(cx, &uid);
    rig.tap(cx, 2, 2);
    rig.click(cx, ("layer-name", 0usize));
    rig.type_text(cx, "Base");
    rig.press(cx, "enter");

    cx.update(request_quit);
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
    let settings = std::fs::read_to_string(rig.settings_file(&uid)).unwrap();
    assert!(settings.contains("\"Base\""), "{settings}");
    let mut days = Vec::new();
    day_files(&rig.user_data().join("sync/keyboards").join(&uid), &mut days);
    let records: String = days.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
    assert!(records.contains("\"matrix"), "no matrix records in {days:?}: {records}");
    assert!(!rig.user_data().join("quit-pending.json").exists());
    let snapshot = rig.snapshot(cx);
    assert!(matches!(snapshot.connection, Connection::Disconnected));
}

#[gpui_kit::test]
fn a_quit_sequence_that_fails_leaves_the_marker_and_a_failure(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    cx.update(|cx| app_state(cx).backend().fail_next_quit());
    cx.update(request_quit);
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
    assert!(cx.update(|cx| has_failed(cx)));
    let marker = std::fs::read_to_string(rig.user_data().join("quit-pending.json")).unwrap();
    assert!(marker.contains("keyboardSession"), "{marker}");
}

#[gpui_kit::test]
fn closing_the_last_window_quits_without_the_tray(cx: &mut TestAppContext) {
    let mut rig = start(cx, "");
    rig.connect(cx);
    rig.close_window(cx);
    // On macOS the app stays for the Dock icon, as the Tauri app does.
    assert_eq!(cx.update(|cx| is_quitting(cx)), !cfg!(target_os = "macos"));
    if !cfg!(target_os = "macos") {
        rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
    }
}

#[gpui_kit::test]
fn the_next_launch_reopens_the_last_keyboard(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    cx.update(request_quit);
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
    let next = start_in(cx, rig.copy_user_data(), rig.plug.clone());
    next.wait(cx, "the restored keyboard", |rig, cx| rig.exists(cx, "primary-pane"));
}

#[gpui_kit::test]
fn the_application_menu_holds_the_tauri_app_s_items_and_quits_through_the_sequence(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    cx.update(pipette_ui::state::app_menu::install);
    let menus = cx.update(|cx| cx.get_menus()).unwrap();
    let names: Vec<(String, Vec<String>)> = menus
        .iter()
        .map(|menu| {
            let items = menu.items.iter().map(|item| match item {
                gpui_kit::OwnedMenuItem::Action { name, .. } => name.clone(),
                _ => "-".to_owned(),
            });
            (menu.name.to_string(), items.collect())
        })
        .collect();
    let list = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        names,
        vec![
            (
                "Pipette".to_owned(),
                list(&["About Pipette", "-", "Hide Pipette", "Hide Others", "Show All", "-", "Quit Pipette"]),
            ),
            ("Edit".to_owned(), list(&["Undo", "Redo", "-", "Cut", "Copy", "Paste", "Select All"]),),
        ]
    );
    rig.with(cx, |window, cx| window.dispatch_keystroke(Keystroke::parse("cmd-q").unwrap(), cx));
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
}

#[gpui_kit::test]
fn a_window_that_cannot_open_is_told_about_before_the_app_quits(cx: &mut TestAppContext) {
    let rig = start_without_window(cx);
    let told = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&told);
    cx.update(|cx| {
        cx.set_global(FailureNotice(Arc::new(move |message: &str| {
            keep.lock().unwrap().push(message.to_owned());
        })));
        window_failed("no surface", cx);
        assert!(has_failed(cx));
    });
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
    let told = told.lock().unwrap();
    assert_eq!(told.len(), 1);
    assert!(told[0].ends_with("Details: no surface"), "{}", told[0]);
}

/// Lets what is due run, in real time for the session's thread, without
/// asking for a frame: only a notification draws the window.
fn idle(cx: &mut TestAppContext, mut done: impl FnMut(&mut TestAppContext) -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_millis(20));
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        assert!(std::time::Instant::now() < until, "timed out");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[gpui_kit::test]
fn keys_typed_while_recording_draw_nothing(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"trayResident": true}"#);
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    rig.record(cx, &uid);
    rig.settled(cx);
    let pause = |cx: &mut TestAppContext| {
        let mut left = 10;
        idle(cx, |_| {
            left -= 1;
            left == 0
        });
    };
    pause(cx);
    let root = rig.root();
    let draws = cx.update(|cx| root.read(cx).draws());
    let typed = rig.snapshot(cx).recording.keystrokes;

    for count in 1..=3 {
        rig.plug.press(2, 2);
        idle(cx, |cx| rig.snapshot(cx).recording.keystrokes == typed + count);
        rig.plug.release(2, 2);
        pause(cx);
    }
    // The tray is told of the counts once a second.
    idle(cx, |_| rig.os.last().count == (typed + 3) as f64);
    assert_eq!(cx.update(|cx| root.read(cx).draws()), draws);
}

#[gpui_kit::test]
fn the_key_tester_draws_only_when_the_keys_held_change(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.open_settings(cx);
    let row = ElementId::Name("overlay-matrix-row".into());
    rig.click(cx, ElementId::NamedChild(Arc::new(row), "toggle".into()));
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the tester", |rig, cx| rig.snapshot(cx).matrix.tester);
    let steps = |cx: &mut TestAppContext, mut left: u32| {
        idle(cx, |_| {
            left -= 1;
            left == 0
        });
    };
    steps(cx, 20);
    let root = rig.root();
    let draws = |cx: &mut TestAppContext| cx.update(|cx| root.read(cx).draws());
    let idle_draws = draws(cx);
    // The matrix is polled all along.
    steps(cx, 20);
    assert_eq!(draws(cx), idle_draws);

    rig.plug.press(2, 2);
    idle(cx, |cx| rig.snapshot(cx).matrix.pressed.contains(&(2, 2)));
    steps(cx, 10);
    let held = draws(cx);
    assert!(held > idle_draws);
    steps(cx, 20);
    assert_eq!(draws(cx), held);
}

/// Asks the window to close, as its close button does.
fn ask_to_close(rig: &Rig, cx: &mut TestAppContext) -> bool {
    let window = cx.update(|cx| pipette_ui::state::main_window(cx)).expect("a window");
    let closes = VisualTestContext::from_window(window, cx).simulate_close();
    rig.frame(cx);
    closes
}

#[gpui_kit::test]
fn closing_to_the_tray_hides_the_window_with_its_drafts(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, r#"{"trayResident": true}"#, Answer::Shown);
    rig.close_app_window(cx);
    rig.open_window(cx);
    rig.connect(cx);
    rig.click(cx, ElementId::Name("picker-tab-tapDance".into()));
    rig.click(cx, "tap-dance-json-editor-btn");
    rig.wait(cx, "the JSON editor", |rig, cx| rig.exists(cx, "json-editor"));
    rig.click(cx, "json-editor-textarea");
    rig.press(cx, "secondary-a");
    // No JSON, which the editor says: the draft is in it.
    rig.type_text(cx, "[ an hour of work ]");
    assert!(rig.exists(cx, "json-editor-error"));

    assert!(!ask_to_close(&rig, cx), "the window stays");
    assert!(cx.update(|cx| pipette_ui::state::is_hidden(cx)));
    assert!(!cx.update(|cx| is_quitting(cx)));
    assert_eq!(*rig.os.visible.borrow(), [false]);

    rig.inbound.send(Inbound::Tray(TrayEvent::Show)).unwrap();
    rig.wait(cx, "the window", |_, cx| cx.update(|cx| !pipette_ui::state::is_hidden(cx)));
    assert_eq!(*rig.os.visible.borrow(), [false, true]);
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
    assert!(rig.exists(cx, "json-editor-error"), "the draft is still there");

    // Quitting from the tray asks nothing, as the Tauri app.
    ask_to_close(&rig, cx);
    rig.inbound.send(Inbound::Tray(TrayEvent::Quit)).unwrap();
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
}

#[gpui_kit::test]
fn a_window_without_a_tray_closes(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    assert!(ask_to_close(&rig, cx));
    assert!(rig.os.visible.borrow().is_empty());
}

#[gpui_kit::test]
fn a_hidden_window_does_not_read_the_keys_for_the_key_tester(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, r#"{"trayResident": true}"#, Answer::Shown);
    rig.close_app_window(cx);
    rig.open_window(cx);
    rig.connect(cx);
    rig.open_settings(cx);
    let row = ElementId::Name("overlay-matrix-row".into());
    rig.click(cx, ElementId::NamedChild(Arc::new(row), "toggle".into()));
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the tester", |rig, cx| rig.snapshot(cx).matrix.tester);

    ask_to_close(&rig, cx);
    rig.wait(cx, "hidden", |_, cx| cx.update(|cx| pipette_ui::state::is_hidden(cx)));
    let pause = |cx: &mut TestAppContext| {
        let mut left = 15;
        idle(cx, |_| {
            left -= 1;
            left == 0
        });
    };
    // The command reaches the session's thread.
    pause(cx);
    rig.plug.press(2, 2);
    pause(cx);
    assert!(rig.snapshot(cx).matrix.pressed.is_empty());

    rig.inbound.send(Inbound::Tray(TrayEvent::Show)).unwrap();
    rig.wait(cx, "the key down", |rig, cx| rig.snapshot(cx).matrix.pressed.contains(&(2, 2)));
}

#[gpui_kit::test]
fn a_hidden_window_that_cannot_be_shown_gives_way_to_a_new_one(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, r#"{"trayResident": true}"#, Answer::Shown);
    rig.close_app_window(cx);
    rig.open_window(cx);
    let old = cx.update(|cx| pipette_ui::state::main_window(cx)).expect("a window");
    ask_to_close(&rig, cx);
    rig.os.refused.set(Some(true));
    rig.inbound.send(Inbound::Tray(TrayEvent::Show)).unwrap();
    idle(cx, |cx| cx.update(|cx| cx.windows().len() == 1 && pipette_ui::state::main_window(cx) != Some(old)));
    assert!(!cx.update(|cx| pipette_ui::state::is_hidden(cx)));
    assert!(!cx.update(|cx| is_quitting(cx)));
}

#[gpui_kit::test]
fn a_window_that_cannot_be_hidden_stays_on_the_screen(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, r#"{"trayResident": true}"#, Answer::Shown);
    rig.close_app_window(cx);
    rig.open_window(cx);
    rig.os.refused.set(Some(false));
    ask_to_close(&rig, cx);
    idle(cx, |cx| cx.update(|cx| !pipette_ui::state::is_hidden(cx)));
    assert_eq!(*rig.os.visible.borrow(), [false, true]);
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
}

#[gpui_kit::test]
fn a_window_opened_by_a_later_start_keeps_the_app_after_the_first_failed(cx: &mut TestAppContext) {
    let mut rig = start_without_window(cx);
    // What closing the dialog about the first window runs.
    rig.open_window(cx);
    cx.update(failure_told);
    assert!(!cx.update(|cx| is_quitting(cx)));
    assert!(!cx.update(|cx| has_failed(cx)));

    rig.close_app_window(cx);
    cx.update(failure_told);
    assert!(cx.update(|cx| is_quitting(cx)));
}

#[gpui_kit::test]
fn a_window_in_full_screen_leaves_it_before_it_is_hidden(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, r#"{"trayResident": true}"#, Answer::Shown);
    rig.close_app_window(cx);
    rig.open_window(cx);
    let window = cx.update(|cx| pipette_ui::state::main_window(cx)).expect("a window");
    let full_screen =
        |cx: &mut TestAppContext| cx.update_window(window, |_, window, _| window.is_fullscreen()).unwrap();
    cx.update_window(window, |_, window, _| window.toggle_fullscreen()).unwrap();
    assert!(full_screen(cx));

    ask_to_close(&rig, cx);
    assert!(!full_screen(cx));
    assert!(rig.os.visible.borrow().is_empty(), "the animation is waited for");
    cx.executor().advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(*rig.os.visible.borrow(), [false]);

    rig.inbound.send(Inbound::Tray(TrayEvent::Show)).unwrap();
    idle(cx, |cx| full_screen(cx));
    assert_eq!(*rig.os.visible.borrow(), [false, true]);
}
