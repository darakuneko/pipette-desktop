// SPDX-License-Identifier: GPL-2.0-or-later
//! A lost keyboard, closing and opening the window, and quitting.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use gpui_kit::{AppContext as _, ElementId, Entity, Keystroke, TestAppContext, VisualTestContext, px, size};
use pipette_session::Connection;
use pipette_ui::screens::RootView;
use pipette_ui::state::os::TrayEvent;
use pipette_ui::state::{
    FailureNotice, Inbound, app_state, failure_told, has_failed, is_quitting, main_window, quit_finished,
    request_quit, window_failed,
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
fn quitting_in_full_screen_saves_the_size_from_before(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"windowState": {"x": 30, "y": 20, "width": 1500, "height": 1030}}"#);
    let window = cx.update(|cx| main_window(cx)).unwrap();
    window.update(cx, |_, window, _| window.toggle_fullscreen()).unwrap();
    cx.run_until_parked();
    cx.simulate_window_resize(window, size(px(1900.), px(1060.)));
    cx.run_until_parked();

    cx.update(request_quit);
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
    let config = std::fs::read_to_string(rig.user_data().join("config.json")).unwrap();
    let saved = pipette_js_json::parse(&config).unwrap();
    let state = saved.as_object().unwrap().get("windowState").unwrap().as_object().unwrap();
    assert_eq!(state.get("width"), Some(&pipette_js_json::Value::Number(1500.)), "{config}");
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
    // On macOS the app stays for the Dock icon.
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
fn the_application_menu_holds_its_items_and_quits_through_the_sequence(cx: &mut TestAppContext) {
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
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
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

/// Waits until the session has run what it was told before, a poll of the
/// matrix that was under way included.
fn flushed(cx: &mut TestAppContext) {
    let ticket = cx.update(|cx| app_state(cx).session.read(cx).handle().flushed());
    ticket.wait().unwrap();
}

/// How many polls, and the keys down at the latest.
type Seen = (usize, BTreeSet<(u32, u32)>);

/// The polls of the matrix from now on.
#[derive(Clone, Default)]
struct Polls(Arc<Mutex<Seen>>);

impl Polls {
    fn watch(cx: &mut TestAppContext) -> Self {
        let polls = Self::default();
        let seen = Arc::clone(&polls.0);
        cx.update(|cx| {
            app_state(cx).session.read(cx).handle().subscribe_matrix(move |sample| {
                let mut seen = seen.lock().unwrap();
                *seen = (seen.0 + 1, (*sample.pressed).clone());
            })
        });
        polls
    }

    fn count(&self) -> usize {
        self.0.lock().unwrap().0
    }

    /// Waits for `more` polls, the latest with the key at `key` down or up as
    /// `down` says.
    fn wait(&self, cx: &mut TestAppContext, more: usize, key: (u32, u32), down: bool) {
        let until = self.count() + more;
        idle(cx, |_| {
            let seen = self.0.lock().unwrap();
            seen.0 >= until && seen.1.contains(&key) == down
        });
    }
}

/// The draws of the window once the session has done what it was told and the
/// window has caught up with it: no more until something else happens.
fn draws_at_rest(cx: &mut TestAppContext, root: &Entity<RootView>) -> u64 {
    flushed(cx);
    idle(cx, |cx| {
        cx.update(|cx| {
            let session = app_state(cx).session.read(cx);
            session.snapshot().revision == session.handle().snapshot().revision
        })
    });
    let mut draws = cx.update(|cx| root.read(cx).draws());
    let mut quiet = 0;
    idle(cx, |cx| {
        let now = cx.update(|cx| root.read(cx).draws());
        quiet = if now == draws { quiet + 1 } else { 0 };
        draws = now;
        quiet == 10
    });
    draws
}

#[gpui_kit::test]
fn keys_typed_while_recording_draw_nothing(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"trayResident": true}"#);
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    let minute = || std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() / 60;
    let began = minute();
    rig.record(cx, &uid);
    rig.settled(cx);
    let polls = Polls::watch(cx);
    let root = rig.root();
    // What was typed in a minute is saved a few seconds after its end, which
    // draws once: typing is tried again as often as a minute has ended.
    for saves in 1.. {
        let draws = draws_at_rest(cx, &root);
        let typed = rig.snapshot(cx).recording.keystrokes;

        for count in 1..=3 {
            rig.plug.press(2, 2);
            idle(cx, |cx| rig.snapshot(cx).recording.keystrokes == typed + count);
            rig.plug.release(2, 2);
            // Read as released, so that the next press is one of its own.
            polls.wait(cx, 1, (2, 2), false);
        }
        // The tray is told of the counts once a second.
        idle(cx, |_| rig.os.last().count == (typed + 3) as f64);
        let after = draws_at_rest(cx, &root);
        if after == draws {
            return;
        }
        assert!(began + saves <= minute(), "drew {} times", after - draws);
    }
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
    let polls = Polls::watch(cx);
    let root = rig.root();
    let idle_draws = draws_at_rest(cx, &root);
    // The matrix is polled all along.
    polls.wait(cx, 10, (2, 2), false);
    assert_eq!(draws_at_rest(cx, &root), idle_draws);

    rig.plug.press(2, 2);
    polls.wait(cx, 1, (2, 2), true);
    let held = draws_at_rest(cx, &root);
    assert!(held > idle_draws);
    polls.wait(cx, 10, (2, 2), true);
    assert_eq!(draws_at_rest(cx, &root), held);
}

/// Asks the window to close, as its close button does.
pub(crate) fn ask_to_close(rig: &Rig, cx: &mut TestAppContext) -> bool {
    let window = cx.update(|cx| pipette_ui::state::main_window(cx)).expect("a window");
    let closes = VisualTestContext::from_window(window, cx).simulate_close();
    rig.frame(cx);
    closes
}

/// Opens a dialog that holds what is not saved.
fn open_an_editor(rig: &Rig, cx: &mut TestAppContext) {
    rig.click(cx, ElementId::Name("picker-tab-tapDance".into()));
    rig.click(cx, "tap-dance-json-editor-btn");
    rig.wait(cx, "the JSON editor", |rig, cx| rig.exists(cx, "json-editor"));
}

#[gpui_kit::test]
fn closing_to_the_tray_closes_a_window_that_holds_no_work(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, r#"{"trayResident": true}"#, Answer::Shown);
    rig.close_app_window(cx);
    rig.open_window(cx);
    rig.connect(cx);
    assert!(ask_to_close(&rig, cx));
    assert!(rig.os.visible.borrow().is_empty(), "it is not hidden");
    rig.close_app_window(cx);
    assert!(!cx.update(|cx| is_quitting(cx)));

    // From the tray it comes back with the keyboard.
    rig.inbound.send(Inbound::Tray(TrayEvent::Show)).unwrap();
    idle(cx, |cx| cx.update(|cx| main_window(cx).is_some()));
    rig.adopt_window(cx);
    rig.wait(cx, "the keymap", |rig, cx| rig.exists(cx, "primary-pane"));
}

/// The picker starts on its first tab again, so what was picked in another is
/// no longer seen: a click on a key must not write it.
#[gpui_kit::test]
fn a_window_opened_again_has_no_keycodes_picked(cx: &mut TestAppContext) {
    let mut rig = start(cx, r#"{"trayResident": true}"#);
    rig.connect(cx);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.picked_click(0, &[4, 5], Default::default(), cx));
    });
    assert!(cx.update(|cx| app_state(cx).editor.read(cx).has_picked()));
    rig.close_window(cx);
    rig.open_window(cx);
    assert!(!cx.update(|cx| app_state(cx).editor.read(cx).has_picked()));
}

#[gpui_kit::test]
fn closing_to_the_tray_hides_the_window_with_its_drafts(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, r#"{"trayResident": true}"#, Answer::Shown);
    rig.close_app_window(cx);
    rig.open_window(cx);
    rig.connect(cx);
    open_an_editor(&rig, cx);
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

    // Quitting from the tray asks nothing.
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
fn a_window_off_the_screen_does_not_read_the_keys_for_the_key_tester(cx: &mut TestAppContext) {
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

    let polls = Polls::watch(cx);
    assert!(ask_to_close(&rig, cx));
    rig.close_app_window(cx);
    // The session has been told: no poll is made from here on.
    flushed(cx);
    let before = polls.count();
    rig.plug.press(2, 2);
    // Many times the interval of the polls.
    std::thread::sleep(std::time::Duration::from_millis(300));
    flushed(cx);
    assert_eq!(polls.count(), before);

    rig.inbound.send(Inbound::Tray(TrayEvent::Show)).unwrap();
    polls.wait(cx, 1, (2, 2), true);
}

#[gpui_kit::test]
fn a_hidden_window_that_cannot_be_shown_gives_way_to_a_new_one(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, r#"{"trayResident": true}"#, Answer::Shown);
    rig.close_app_window(cx);
    rig.open_window(cx);
    rig.connect(cx);
    open_an_editor(&rig, cx);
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
    rig.connect(cx);
    open_an_editor(&rig, cx);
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
    rig.connect(cx);
    open_an_editor(&rig, cx);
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

/// The setting is changed in another program, so it is asked for again when
/// the window comes back to the front.
#[gpui_kit::test]
fn the_setting_for_less_motion_is_obeyed(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    assert!(!cx.update(|cx| cx.reduce_motion()), "the system says nothing");

    for less in [true, false] {
        rig.os.less_motion.set(Some(less));
        rig.leave_and_come_back(cx);
        assert_eq!(cx.update(|cx| cx.reduce_motion()), less);
    }
}
