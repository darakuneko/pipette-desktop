// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test, the typing view and Record in the app: entered from the
//! status bar, fed by the virtual keyboard's matrix, kept across a restart.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::{Keystroke, TestAppContext};
use pipette_js_json::{Object, Value};
use pipette_session::TypingMode;
use pipette_typing_test::run_state::RunStatus;
use pipette_ui::state::{TypingView, app_state, quit_finished, request_quit, typing_model};

use crate::lifecycle::ask_to_close;
use crate::rig::{Rig, start, start_in};
use crate::wire::{COLS, ROWS};

/// The consent a run log and the first recording need.
const CONSENTED: &str = r#"{"typingRecordingConsentAccepted": true}"#;
const ONE_WORD: &str = r#"{"mode":"words","wordCount":2}"#;

fn uid(rig: &Rig, cx: &mut TestAppContext) -> String {
    rig.snapshot(cx).keyboard.as_ref().expect("a keyboard").uid()
}

fn settings(rig: &Rig, uid: &str) -> Value {
    let text = std::fs::read_to_string(rig.settings_file(uid)).unwrap_or_default();
    pipette_js_json::parse(&text).unwrap_or(Value::Null)
}

fn field(rig: &Rig, uid: &str, key: &str) -> Option<Value> {
    settings(rig, uid).as_object().and_then(|o| o.get(key)).cloned()
}

fn text_field(rig: &Rig, uid: &str, key: &str) -> Option<String> {
    field(rig, uid, key).and_then(|v| v.as_str().map(str::to_owned))
}

fn patch(rig: &Rig, cx: &mut TestAppContext, uid: &str, fields: &[(&str, &str)]) {
    let mut object = Object::new();
    for (key, json) in fields {
        object.insert(*key, pipette_js_json::parse(json).unwrap());
    }
    let uid = uid.to_owned();
    cx.update(|cx| {
        let session = app_state(cx).session.read(cx).handle().clone();
        drop(session.patch_settings(&uid, object));
    });
    let written = fields[0].0.to_owned();
    rig.wait(cx, "the settings", |rig, _| field(rig, &uid, &written).is_some());
}

fn view(cx: &mut TestAppContext) -> TypingView {
    cx.update(|cx| typing_model(cx).read(cx).shown(cx))
}

fn typing_mode(rig: &Rig, cx: &mut TestAppContext) -> Option<TypingMode> {
    rig.snapshot(cx).matrix.typing
}

/// Connects and opens the typing test with its button, unlocking the
/// keyboard it asks to unlock.
fn enter_test(rig: &Rig, cx: &mut TestAppContext) {
    rig.click(cx, "typing-test-button");
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    assert!(!rig.exists(cx, "typing-words"));
    rig.unlock(cx);
    wait_test(rig, cx);
}

fn wait_test(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the typing test", |rig, cx| {
        typing_mode(rig, cx) == Some(TypingMode::Test) && rig.exists(cx, "typing-test")
    });
    // A headless window is not active on its own, and a test without the
    // window's focus is paused.
    rig.with(cx, |window, _| window.activate_window());
    rig.frame(cx);
}

/// Reads the run of the screen.
fn run<R>(
    rig: &Rig,
    cx: &mut TestAppContext,
    read: impl FnOnce(&pipette_typing_test::host::TypingTestHost) -> R,
) -> R {
    let root = rig.root();
    cx.update(|cx| {
        let screen = root.read(cx).typing_screen(cx).expect("a typing screen");
        screen.read(cx).with_host(read)
    })
}

fn status(rig: &Rig, cx: &mut TestAppContext) -> RunStatus {
    run(rig, cx, |host| host.state().status)
}

/// Waits for a run that waits for its first key.
fn wait_words(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the words", |rig, cx| status(rig, cx) == RunStatus::Waiting && !words(rig, cx).is_empty());
}

fn current(rig: &Rig, cx: &mut TestAppContext) -> (usize, String) {
    run(rig, cx, |host| {
        (host.state().current_word_index, host.state().current_input.to_string_lossy().into_owned())
    })
}

fn words(rig: &Rig, cx: &mut TestAppContext) -> Vec<String> {
    run(rig, cx, |host| host.state().words.iter().map(|w| w.to_string_lossy().into_owned()).collect())
}

/// Where the key of a letter, or of the space, is on layer 0: a plain key or
/// the tap of a tap-hold one.
fn position(rig: &Rig, ch: char) -> (i32, i32) {
    let keycode =
        if ch == ' ' { 0x2C } else { 0x04 + u16::try_from(u32::from(ch) - u32::from('a')).unwrap() };
    let found = (0..ROWS)
        .flat_map(|row| (0..COLS).map(move |col| (row, col)))
        .find(|&(row, col)| {
            let held = rig.plug.key(0, row, col);
            // Mod-tap and layer-tap keys.
            held == keycode || (0x2000..0x5000).contains(&held) && held & 0xFF == keycode
        })
        .unwrap_or_else(|| panic!("no key for {ch:?}"));
    (i32::try_from(found.0).unwrap(), i32::try_from(found.1).unwrap())
}

/// A key goes down on the matrix, its character reaches the window as a
/// keyboard's does, and it comes up.
fn type_char(rig: &Rig, cx: &mut TestAppContext, ch: char) {
    let (row, col) = position(rig, ch);
    let pressed = (u32::try_from(row).unwrap(), u32::try_from(col).unwrap());
    rig.plug.press(row, col);
    rig.wait(cx, "the press", |rig, cx| rig.snapshot(cx).matrix.pressed.contains(&pressed));
    const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";
    let name = match LETTERS.find(ch) {
        Some(at) => &LETTERS[at..=at],
        None => "space",
    };
    let key = Keystroke::parse(name).unwrap();
    rig.with(cx, |window, cx| {
        window.dispatch_keystroke(key, cx);
    });
    rig.plug.release(row, col);
    rig.wait(cx, "the release", |rig, cx| !rig.snapshot(cx).matrix.pressed.contains(&pressed));
}

fn type_run(rig: &Rig, cx: &mut TestAppContext) {
    let text = words(rig, cx).join(" ");
    for ch in text.chars() {
        type_char(rig, cx, ch);
    }
    if status(rig, cx) != RunStatus::Finished {
        type_char(rig, cx, ' ');
    }
}

fn quit(rig: &Rig, cx: &mut TestAppContext) {
    cx.update(request_quit);
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
    assert!(!rig.user_data().join("quit-pending.json").exists());
}

/// The next launch on what this one left, with the keyboard locked again.
fn relaunch(rig: &Rig, cx: &mut TestAppContext) -> Rig {
    rig.plug.lock_keyboard();
    start_in(cx, rig.copy_user_data(), rig.plug.clone())
}

/// Connects a keyboard whose stored view is a typing view: its unlock is
/// asked for.
fn restore(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the unlock prompt", |rig, cx| {
        if rig.exists(cx, ("device-button", 0usize)) {
            rig.click(cx, ("device-button", 0usize));
        }
        rig.exists(cx, "unlock-dialog")
    });
    rig.unlock(cx);
}

fn day_files(dir: &Path, found: &mut Vec<PathBuf>) {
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

fn records(rig: &Rig, uid: &str) -> String {
    let mut days = Vec::new();
    day_files(&rig.user_data().join("sync/keyboards").join(uid), &mut days);
    days.iter().filter_map(|p| std::fs::read_to_string(p).ok()).collect()
}

fn results(rig: &Rig, uid: &str) -> usize {
    match field(rig, uid, "typingTestResults") {
        Some(Value::Array(results)) => results.len(),
        _ => 0,
    }
}

#[gpui_kit::test]
fn a_run_typed_on_the_keyboard_is_in_the_history_after_a_restart(cx: &mut TestAppContext) {
    let rig = start(cx, CONSENTED);
    rig.connect(cx);
    let uid = uid(&rig, cx);
    patch(&rig, cx, &uid, &[("typingTestConfig", ONE_WORD), ("keyEditorZoom", "150")]);
    rig.wait(cx, "the keyboard's zoom", |_, cx| cx.update(|cx| pipette_ui::zoom::zoom_factor(cx)) == 150);
    enter_test(&rig, cx);
    // The zoom is the app's while the test is on screen, and Disconnect waits
    // for the test to be left.
    assert_eq!(cx.update(|cx| pipette_ui::zoom::zoom_factor(cx)), 100);
    assert!(rig.exists(cx, "typing-test-status"));
    assert!(!rig.exists(cx, "disconnect-button"));
    assert!(!rig.exists(cx, "view-only-button"));
    wait_words(&rig, cx);
    type_run(&rig, cx);
    assert_eq!(status(&rig, cx), RunStatus::Finished);
    rig.wait(cx, "the timeline", |rig, cx| rig.exists(cx, "typing-timeline-panel"));
    // Quit at once: the result and its log are only handed over, and the
    // quit waits for them.
    quit(&rig, cx);
    assert_eq!(results(&rig, &uid), 1);
    assert_eq!(text_field(&rig, &uid, "viewMode").as_deref(), Some("typingTest"));

    let next = relaunch(&rig, cx);
    restore(&next, cx);
    wait_test(&next, cx);
    next.click(cx, "typing-history-open");
    next.wait(cx, "the history", |rig, cx| rig.exists(cx, ("typing-history-delete", 0usize)));
    assert!(!next.exists(cx, ("typing-history-delete", 1usize)));
    next.wait(cx, "the run log", |rig, cx| rig.exists(cx, ("typing-history-timeline", 0usize)));
    next.click(cx, ("typing-history-timeline", 0usize));
    next.wait(cx, "the timeline", |rig, cx| rig.exists(cx, "typing-timeline-panel"));
    next.press(cx, "escape");
    // A deleted result is gone from the file before the window is.
    next.click(cx, ("typing-history-delete", 0usize));
    next.click(cx, ("typing-history-delete-confirm", 0usize));
    quit(&next, cx);
    assert_eq!(results(&next, &uid), 0);
}

#[gpui_kit::test]
fn the_exit_button_leaves_the_test_and_stores_the_editor(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = uid(&rig, cx);
    enter_test(&rig, cx);
    rig.wait(cx, "the stored view", |rig, _| {
        text_field(rig, &uid, "viewMode").as_deref() == Some("typingTest")
    });
    rig.click(cx, "typing-test-button");
    rig.wait(cx, "the editor", |rig, cx| typing_mode(rig, cx).is_none() && rig.exists(cx, "primary-pane"));
    assert_eq!(view(cx), TypingView::Editor);
    rig.wait(cx, "the stored view", |rig, _| text_field(rig, &uid, "viewMode").as_deref() == Some("editor"));
    // Unlocked now: the test opens at once.
    rig.click(cx, "typing-test-button");
    wait_test(&rig, cx);
    assert!(!rig.exists(cx, "unlock-dialog"));
}

#[gpui_kit::test]
fn a_lock_leaves_the_typing_view_and_keeps_the_stored_one(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = uid(&rig, cx);
    rig.click(cx, "view-only-button");
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the typing view", |rig, cx| rig.exists(cx, "typing-view-only"));
    assert!(!rig.exists(cx, "status-bar"));
    assert_eq!(typing_mode(&rig, cx), Some(TypingMode::View));
    rig.wait(cx, "the stored view", |rig, _| {
        text_field(rig, &uid, "viewMode").as_deref() == Some("typingView")
            && field(rig, &uid, "typingTestViewOnly") == Some(Value::Bool(true))
    });
    cx.update(|cx| {
        let session = app_state(cx).session.read(cx).handle().clone();
        drop(session.on(&session.snapshot()).lock(false));
    });
    rig.wait(cx, "the editor", |rig, cx| rig.exists(cx, "status-bar") && rig.exists(cx, "primary-pane"));
    assert_eq!(text_field(&rig, &uid, "viewMode").as_deref(), Some("typingView"));
    // The View button leaves what the lock left, without an unlock.
    rig.click(cx, "view-only-button");
    rig.wait(cx, "the stored view", |rig, _| {
        text_field(rig, &uid, "viewMode").as_deref() == Some("editor")
            && field(rig, &uid, "typingTestViewOnly") == Some(Value::Bool(false))
    });
    assert!(!rig.exists(cx, "unlock-dialog"));
}

#[gpui_kit::test]
fn the_typing_view_is_left_from_its_menu_and_restored_after_a_restart(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = uid(&rig, cx);
    rig.click(cx, "view-only-button");
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the typing view", |rig, cx| rig.exists(cx, "typing-view-only"));
    rig.wait(cx, "the stored view", |rig, _| {
        text_field(rig, &uid, "viewMode").as_deref() == Some("typingView")
    });
    quit(&rig, cx);
    let next = relaunch(&rig, cx);
    restore(&next, cx);
    next.wait(cx, "the typing view", |rig, cx| rig.exists(cx, "typing-view-only"));
    next.click(cx, "typing-view-only");
    next.click(cx, "typing-view-exit");
    next.wait(cx, "the editor", |rig, cx| rig.exists(cx, "primary-pane"));
    next.wait(cx, "the stored view", |rig, _| text_field(rig, &uid, "viewMode").as_deref() == Some("editor"));
}

/// Imports a text and makes it the test of the keyboard.
fn choose_imported_text(rig: &Rig, cx: &mut TestAppContext, uid: &str) {
    let path = rig.user_data().join("practice.txt");
    std::fs::write(&path, "alpha bravo delta gamma").unwrap();
    let id = cx.update(|cx| {
        let services = app_state(cx).backend().services.clone();
        let entry = services.typing_texts.import_file(&services.stores, &path).unwrap();
        entry.id().unwrap().to_string_lossy().into_owned()
    });
    let config = format!(r#"{{"mode":"fileImport","textId":"{id}"}}"#);
    patch(rig, cx, uid, &[("typingTestConfig", &config)]);
}

/// Types two letters of the imported text and pauses.
fn pause_a_run(rig: &Rig, cx: &mut TestAppContext) {
    wait_words(rig, cx);
    type_char(rig, cx, 'a');
    type_char(rig, cx, 'l');
    rig.click(cx, "typing-pause");
    assert_eq!(status(rig, cx), RunStatus::Paused);
}

fn assert_paused(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the paused run", |rig, cx| {
        rig.exists(cx, "typing-resume") && status(rig, cx) == RunStatus::Paused
    });
    assert_eq!(current(rig, cx), (0, "al".to_owned()));
}

#[gpui_kit::test]
fn a_paused_test_comes_back_after_the_window_the_keyboard_and_the_app(cx: &mut TestAppContext) {
    let mut rig = start(cx, r#"{"trayResident": true}"#);
    rig.connect(cx);
    let uid = uid(&rig, cx);
    choose_imported_text(&rig, cx, &uid);
    enter_test(&rig, cx);
    pause_a_run(&rig, cx);
    rig.wait(cx, "the stored test", |rig, _| field(rig, &uid, "typingTestMemory").is_some());

    // The window closes: the session leaves the typing mode.
    rig.close_window(cx);
    rig.wait(cx, "the end of the mode", |rig, cx| typing_mode(rig, cx).is_none());
    rig.open_window(cx);
    wait_test(&rig, cx);
    assert_paused(&rig, cx);

    // The keyboard is pulled out and plugged in again.
    rig.plug.unplug();
    rig.wait(cx, "the loss", |rig, cx| rig.exists(cx, "no-device-message"));
    rig.plug.plug_in();
    rig.plug.lock_keyboard();
    restore(&rig, cx);
    wait_test(&rig, cx);
    assert_paused(&rig, cx);

    // And the app quits and starts again.
    quit(&rig, cx);
    let next = relaunch(&rig, cx);
    restore(&next, cx);
    wait_test(&next, cx);
    assert_paused(&next, cx);
    next.click(cx, "typing-resume");
    next.click(cx, "typing-resume-resume");
    assert_eq!(status(&next, cx), RunStatus::Running);
}

#[gpui_kit::test]
fn a_run_cut_short_saves_no_result_and_keeps_its_records(cx: &mut TestAppContext) {
    let mut rig = start(cx, r#"{"trayResident": true, "typingRecordingConsentAccepted": true}"#);
    rig.connect(cx);
    let uid = uid(&rig, cx);
    enter_test(&rig, cx);
    wait_words(&rig, cx);
    let first = words(&rig, cx)[0].chars().next().unwrap();
    type_char(&rig, cx, first);
    assert_eq!(status(&rig, cx), RunStatus::Running);

    // Closed in the middle of the run: a new one starts with the window.
    rig.close_window(cx);
    rig.wait(cx, "the end of the mode", |rig, cx| typing_mode(rig, cx).is_none());
    rig.open_window(cx);
    wait_test(&rig, cx);
    wait_words(&rig, cx);

    // Unplugged in the middle of a run.
    let first = words(&rig, cx)[0].chars().next().unwrap();
    type_char(&rig, cx, first);
    rig.plug.unplug();
    rig.wait(cx, "the loss", |rig, cx| rig.exists(cx, "no-device-message"));
    assert_eq!(view(cx), TypingView::Editor);
    rig.plug.plug_in();
    rig.plug.lock_keyboard();
    restore(&rig, cx);
    wait_test(&rig, cx);
    wait_words(&rig, cx);

    // Quit in the middle of a run. A test's keys are recorded once its run is
    // under way, which the first one starts.
    // Past the first word, which may be a single letter.
    let text = words(&rig, cx).join(" ");
    for ch in text.chars().take(3) {
        type_char(&rig, cx, ch);
    }
    quit(&rig, cx);
    assert_eq!(results(&rig, &uid), 0);
    assert_eq!(field(&rig, &uid, "typingTestMemory"), None);
    let records = records(&rig, &uid);
    assert!(records.contains("\"matrix"), "no matrix records: {records}");
}

/// Turns Record on with its dialog, through the consent and the unlock.
fn record(rig: &Rig, cx: &mut TestAppContext) {
    rig.click(cx, "typing-record-button");
    rig.click(cx, "typing-record-toggle");
    rig.click(cx, "typing-consent-accept");
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the recording", |rig, cx| rig.snapshot(cx).recording.recording);
    rig.click(cx, "typing-record-close");
    assert!(!rig.exists(cx, "typing-record-toggle"));
}

#[gpui_kit::test]
fn closing_to_the_tray_keeps_a_test_underway_and_no_other(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"trayResident": true, "typingRecordingConsentAccepted": true}"#);
    rig.connect(cx);
    enter_test(&rig, cx);
    wait_words(&rig, cx);
    assert!(ask_to_close(&rig, cx), "nothing is typed yet");

    let first = words(&rig, cx)[0].chars().next().unwrap();
    type_char(&rig, cx, first);
    assert_eq!(status(&rig, cx), RunStatus::Running);
    assert!(!ask_to_close(&rig, cx), "the window stays");
    assert!(cx.update(|cx| pipette_ui::state::is_hidden(cx)));
}

/// With "save unnamed" off a result is saved only once it is named.
#[gpui_kit::test]
fn closing_to_the_tray_keeps_a_result_that_is_not_saved(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"trayResident": true, "typingRecordingConsentAccepted": true}"#);
    rig.connect(cx);
    let uid = uid(&rig, cx);
    patch(&rig, cx, &uid, &[("typingTestConfig", ONE_WORD)]);
    enter_test(&rig, cx);
    for save_unnamed in [true, false] {
        let text = save_unnamed.to_string();
        patch(&rig, cx, &uid, &[("typingTestSaveUnnamed", text.as_str())]);
        rig.wait(cx, "the setting", |rig, _| {
            field(rig, &uid, "typingTestSaveUnnamed") == Some(Value::Bool(save_unnamed))
        });
        rig.frame(cx);
        wait_words(&rig, cx);
        type_run(&rig, cx);
        assert_eq!(status(&rig, cx), RunStatus::Finished);
        assert_eq!(ask_to_close(&rig, cx), save_unnamed);
        if save_unnamed {
            rig.click(cx, "typing-start");
        }
    }
}

#[gpui_kit::test]
fn record_keeps_going_with_the_window_closed_and_comes_back_with_the_keyboard(cx: &mut TestAppContext) {
    let mut rig = start(cx, r#"{"trayResident": true}"#);
    rig.connect(cx);
    let uid = uid(&rig, cx);
    record(&rig, cx);
    assert!(rig.exists(cx, "recording-status"));
    rig.tap(cx, 1, 1);
    rig.wait(cx, "the tray's count", |rig, _| rig.os.last().count >= 1.0);

    rig.close_window(cx);
    let before = rig.snapshot(cx).recording.keystrokes;
    rig.tap(cx, 1, 2);
    assert!(rig.snapshot(cx).recording.keystrokes > before);
    rig.open_window(cx);
    rig.wait(cx, "the keymap", |rig, cx| rig.exists(cx, "primary-pane"));

    rig.plug.unplug();
    rig.wait(cx, "the loss", |rig, cx| !rig.snapshot(cx).recording.recording);
    rig.plug.plug_in();
    rig.plug.lock_keyboard();
    // REC is the keyboard's: a locked one asks to be unlocked again.
    restore(&rig, cx);
    rig.wait(cx, "the recording", |rig, cx| rig.snapshot(cx).recording.recording);
    rig.tap(cx, 2, 2);
    quit(&rig, cx);
    assert!(records(&rig, &uid).contains("\"matrix"));
    assert_eq!(field(&rig, &uid, "typingRecordEnabled"), Some(Value::Bool(true)));
}

#[gpui_kit::test]
fn the_status_bar_names_the_key_tester_until_a_test_takes_over(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    assert!(!rig.exists(cx, "matrix-status"));
    cx.update(|cx| {
        let session = app_state(cx).session.read(cx).handle().clone();
        session.on(&session.snapshot()).set_matrix_tester(true);
    });
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the key tester", |rig, cx| rig.exists(cx, "matrix-status"));
    rig.click(cx, "typing-test-button");
    wait_test(&rig, cx);
    assert!(!rig.exists(cx, "matrix-status"));
}

/// The platform window's size; a headless window does not tell its view of a
/// resize, so the content's size stays.
fn window_size(rig: &Rig, cx: &mut TestAppContext) -> (f64, f64) {
    rig.with(cx, |window, _| {
        let size = window.bounds().size;
        (size.width.as_f32().into(), size.height.as_f32().into())
    })
}

#[gpui_kit::test]
fn the_typing_view_makes_the_window_compact_until_the_keyboard_goes(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = uid(&rig, cx);
    let before = window_size(&rig, cx);
    rig.click(cx, "view-only-button");
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    // The default size is stored as the view is first entered.
    rig.wait(cx, "the compact window", |rig, cx| {
        let size = window_size(rig, cx);
        field(rig, &uid, "typingTestViewOnlyWindowSize").is_some() && size.0 < before.0 && size.1 < before.1
    });

    rig.plug.unplug();

    rig.wait(cx, "the window as it was", |rig, cx| window_size(rig, cx) == before);
}

#[gpui_kit::test]
fn a_typing_view_opened_again_still_knows_the_size_of_the_window(cx: &mut TestAppContext) {
    let mut rig = start(cx, r#"{"trayResident": true}"#);
    rig.connect(cx);
    let before = window_size(&rig, cx);
    rig.click(cx, "view-only-button");
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the compact window", |rig, cx| window_size(rig, cx).0 < before.0);

    rig.close_window(cx);
    rig.open_window(cx);
    rig.wait(cx, "the compact window again", |rig, cx| window_size(rig, cx).0 < before.0);

    rig.plug.unplug();
    rig.wait(cx, "the window as it was", |rig, cx| window_size(rig, cx) == before);
}

/// A timed run is ended by a poll of the matrix, on the session's thread, so
/// the stored settings can come back before the screen hears of the result.
#[gpui_kit::test]
fn a_timed_run_is_once_in_the_history(cx: &mut TestAppContext) {
    let rig = start(cx, CONSENTED);
    rig.connect(cx);
    let uid = uid(&rig, cx);
    let config = r#"{"mode":"time","duration":1,"punctuation":false,"numbers":false}"#;
    patch(&rig, cx, &uid, &[("typingTestConfig", config)]);
    enter_test(&rig, cx);

    for round in 1..=3 {
        wait_words(&rig, cx);
        let first = words(&rig, cx)[0].chars().next().unwrap();
        type_char(&rig, cx, first);
        rig.wait(cx, "the end of the run", |rig, cx| status(rig, cx) == RunStatus::Finished);
        rig.wait(cx, "the stored result", |rig, _| results(rig, &uid) == round);
        rig.settled(cx);
        assert_eq!(run(&rig, cx, |host| host.history().len()), round, "run {round}");
        rig.click(cx, "typing-start");
    }
}

/// Types the first letter of a new run and returns how many keys it has.
fn type_first(rig: &Rig, cx: &mut TestAppContext) -> f64 {
    wait_words(rig, cx);
    let first = words(rig, cx)[0].chars().next().unwrap();
    type_char(rig, cx, first);
    rig.settled(cx);
    assert_eq!(status(rig, cx), RunStatus::Running);
    run(rig, cx, |host| host.state().total_keystrokes)
}

fn exit_and_enter(rig: &Rig, cx: &mut TestAppContext) {
    rig.click(cx, "typing-test-button");
    rig.wait(cx, "the editor", |rig, cx| typing_mode(rig, cx).is_none() && rig.exists(cx, "primary-pane"));
    rig.click(cx, "typing-test-button");
    wait_test(rig, cx);
}

/// The screen's keys and the session's matrix polls time a run on one clock,
/// however long after the start of the app the screen is made.
#[gpui_kit::test]
fn a_timed_run_goes_on_after_the_test_is_entered_again(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = uid(&rig, cx);
    let config = r#"{"mode":"time","duration":3,"punctuation":false,"numbers":false}"#;
    patch(&rig, cx, &uid, &[("typingTestConfig", config)]);
    // A screen made later than the run is long.
    std::thread::sleep(Duration::from_secs(4));

    enter_test(&rig, cx);
    assert_eq!(type_first(&rig, cx), 1.0);
    exit_and_enter(&rig, cx);
    assert_eq!(type_first(&rig, cx), 1.0);
    assert_eq!(results(&rig, &uid), 0);

    // Another screen, for the keyboard plugged in again.
    rig.plug.unplug();
    rig.wait(cx, "the loss", |rig, cx| rig.exists(cx, "no-device-message"));
    rig.plug.plug_in();
    rig.plug.lock_keyboard();
    restore(&rig, cx);
    wait_test(&rig, cx);
    assert_eq!(type_first(&rig, cx), 1.0);
    assert_eq!(results(&rig, &uid), 0);
}

#[gpui_kit::test]
fn words_and_a_paused_run_go_on_after_the_test_is_entered_again(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = uid(&rig, cx);
    patch(&rig, cx, &uid, &[("typingTestConfig", ONE_WORD)]);
    std::thread::sleep(Duration::from_secs(2));
    enter_test(&rig, cx);
    exit_and_enter(&rig, cx);
    wait_words(&rig, cx);
    type_run(&rig, cx);
    rig.wait(cx, "the result", |rig, _| results(rig, &uid) == 1);

    choose_imported_text(&rig, cx, &uid);
    rig.wait(cx, "the text", |rig, cx| {
        status(rig, cx) == RunStatus::Waiting && words(rig, cx).first().is_some_and(|w| w == "alpha")
    });
    pause_a_run(&rig, cx);
    exit_and_enter(&rig, cx);
    assert_paused(&rig, cx);
    rig.click(cx, "typing-resume");
    rig.click(cx, "typing-resume-resume");
    type_char(&rig, cx, 'p');
    rig.settled(cx);
    assert_eq!(status(&rig, cx), RunStatus::Running);
    assert_eq!(current(&rig, cx), (0, "alp".to_owned()));
    let elapsed = run(&rig, cx, |host| {
        let state = host.state();
        state.seen_at_ms.zip(state.start_time).map(|(seen, start)| seen - start)
    });
    assert!(elapsed.is_some_and(|ms| (0.0..60_000.0).contains(&ms)), "{elapsed:?}");
}
