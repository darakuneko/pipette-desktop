// SPDX-License-Identifier: GPL-2.0-or-later
//! A lost keyboard, closing and opening the window, and quitting.

use std::path::Path;

use gpui_kit::{Keystroke, TestAppContext};
use pipette_session::Connection;
use pipette_ui::state::{app_state, has_failed, is_quitting, quit_finished, request_quit};

use crate::rig::{Rig, start, start_in};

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
    assert!(cx.update(|cx| is_quitting(cx)));
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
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
