// SPDX-License-Identifier: GPL-2.0-or-later
//! The app without a window: the tray, closing and coming back, a second
//! launch, starting in the tray and starting at sign-in.

use std::time::Duration;

use gpui_kit::TestAppContext;
use pipette_js_json::Value;
use pipette_ui::state::os::TrayEvent;
use pipette_ui::state::tray::status::TrayStatus;
use pipette_ui::state::{self, Inbound, app_state, is_quitting, quit_finished};

use crate::os::Answer;
use crate::rig::{Rig, launch_program, start, start_as_program};

const RESIDENT: &str = r#"{"trayResident": true}"#;
const IN_TRAY: &str = r#"{"trayResident": true, "startInTray": true}"#;

fn windows(cx: &mut TestAppContext) -> usize {
    cx.run_until_parked();
    cx.update(|cx| cx.windows().len())
}

fn has_window(cx: &mut TestAppContext) -> bool {
    cx.run_until_parked();
    cx.update(|cx| state::main_window(cx).is_some())
}

fn send(rig: &Rig, cx: &mut TestAppContext, message: Inbound) {
    rig.inbound.send(message).unwrap();
    cx.run_until_parked();
}

fn set_config(cx: &mut TestAppContext, key: &str, value: bool) {
    let key = key.to_owned();
    cx.update(|cx| {
        let config = app_state(cx).config.clone();
        config.update(cx, |config, cx| config.set(&key, Value::Bool(value), cx));
    });
    cx.run_until_parked();
}

fn quits(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
}

/// The last window has closed with no tray icon to open it again: the app
/// quits, but on macOS, where it stays for the Dock icon, as the Tauri app
/// does.
fn left_without_a_tray(rig: &Rig, cx: &mut TestAppContext) {
    assert_eq!(cx.update(|cx| is_quitting(cx)), !cfg!(target_os = "macos"));
    if cfg!(target_os = "macos") {
        assert!(!has_window(cx));
    } else {
        quits(rig, cx);
    }
}

#[gpui_kit::test]
fn closing_quits_when_no_host_draws_the_tray(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, RESIDENT, Answer::NoHost);
    assert_eq!(rig.os.shown.borrow().len(), 1);
    assert_eq!(windows(cx), 1);
    rig.close_app_window(cx);
    left_without_a_tray(&rig, cx);
}

#[gpui_kit::test]
fn closing_quits_until_the_tray_has_answered(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, RESIDENT, Answer::Silent);
    rig.close_app_window(cx);
    left_without_a_tray(&rig, cx);
}

#[gpui_kit::test]
fn a_tray_that_goes_away_brings_the_window_back(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, RESIDENT, Answer::Shown);
    rig.close_app_window(cx);
    assert!(!has_window(cx));
    assert!(!cx.update(|cx| is_quitting(cx)));

    let generation = rig.os.generation();
    let reason = "the shell restarted".to_owned();
    send(&rig, cx, Inbound::Tray(TrayEvent::Unavailable { generation, reason }));
    assert!(has_window(cx));
    // Without the icon, closing quits again.
    rig.close_app_window(cx);
    left_without_a_tray(&rig, cx);
}

#[gpui_kit::test]
fn turning_the_tray_off_takes_the_icon_away_and_opens_the_window(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, RESIDENT, Answer::Shown);
    rig.close_app_window(cx);
    set_config(cx, "trayResident", false);
    assert_eq!(rig.os.removed.get(), 1);
    assert!(has_window(cx));
    // An answer of the icon taken away is dropped.
    let generation = rig.os.generation();
    send(&rig, cx, Inbound::Tray(TrayEvent::Shown { generation }));
    rig.close_app_window(cx);
    left_without_a_tray(&rig, cx);
}

#[gpui_kit::test]
fn the_menu_shows_the_window_and_quits(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, RESIDENT, Answer::Shown);
    send(&rig, cx, Inbound::Tray(TrayEvent::Show));
    assert_eq!(windows(cx), 1);
    rig.close_app_window(cx);
    send(&rig, cx, Inbound::Tray(TrayEvent::Show));
    send(&rig, cx, Inbound::Tray(TrayEvent::Show));
    assert_eq!(windows(cx), 1);

    send(&rig, cx, Inbound::Tray(TrayEvent::Quit));
    quits(&rig, cx);
}

#[gpui_kit::test]
fn the_sign_in_entry_follows_the_config(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"autoLaunch": true}"#);
    assert_eq!(*rig.os.autostart.borrow(), [true]);
    set_config(cx, "autoLaunch", false);
    assert_eq!(*rig.os.autostart.borrow(), [true, false]);
}

#[gpui_kit::test]
fn a_second_launch_shows_the_window(cx: &mut TestAppContext) {
    let mut rig = start_as_program(cx, RESIDENT, Answer::Shown);
    rig.close_app_window(cx);
    send(&rig, cx, Inbound::SecondLaunch);
    assert_eq!(windows(cx), 1);
    send(&rig, cx, Inbound::SecondLaunch);
    assert_eq!(windows(cx), 1);
}

#[gpui_kit::test]
fn the_tray_follows_the_keyboard_and_the_recording(cx: &mut TestAppContext) {
    let rig = start(cx, RESIDENT);
    assert_eq!(rig.os.last(), TrayStatus::default());
    rig.connect(cx);
    rig.wait(cx, "the name", |rig, _| rig.os.last().keyboard_name.as_deref() == Some("Virtual Keyboard"));
    assert!(!rig.os.last().recording);

    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    rig.record(cx, &uid);
    rig.wait(cx, "the recording", |rig, _| rig.os.last().recording);

    // The counters are sent once a second at most.
    let sent = rig.os.updates.borrow().len();
    for col in 0..3 {
        rig.tap(cx, 1, col);
    }
    assert!(rig.os.updates.borrow().len() <= sent + 1);
    cx.executor().advance_clock(Duration::from_secs(2));
    rig.wait(cx, "the count", |rig, _| rig.os.last().count >= 3.0);
    assert!(rig.os.last().kpm >= 3.0);
    assert!(rig.os.updates.borrow().len() <= sent + 3);

    rig.click(cx, "disconnect-button");
    rig.wait(cx, "no keyboard", |rig, _| rig.os.last().keyboard_name.is_none());
}

#[gpui_kit::test]
fn a_launch_into_the_tray_opens_no_window(cx: &mut TestAppContext) {
    let rig = start_as_program(cx, IN_TRAY, Answer::Shown);
    assert_eq!(windows(cx), 0);
    assert!(!cx.update(|cx| is_quitting(cx)));
    send(&rig, cx, Inbound::Tray(TrayEvent::Show));
    assert_eq!(windows(cx), 1);
}

#[gpui_kit::test]
fn a_launch_into_a_tray_that_is_not_shown_opens_the_window(cx: &mut TestAppContext) {
    let _rig = start_as_program(cx, IN_TRAY, Answer::NoHost);
    assert_eq!(windows(cx), 1);
}

#[gpui_kit::test]
fn a_launch_into_a_silent_tray_opens_the_window_after_a_while(cx: &mut TestAppContext) {
    let _rig = start_as_program(cx, IN_TRAY, Answer::Silent);
    assert_eq!(windows(cx), 0);
    cx.executor().advance_clock(Duration::from_secs(6));
    assert_eq!(windows(cx), 1);
}

/// The launch starts in the tray with recording on: the restored keyboard
/// asks for the unlock, which the window opens for and hides with, to be the
/// window a second start shows.
#[gpui_kit::test]
fn a_launch_into_the_tray_opens_the_window_for_the_unlock(cx: &mut TestAppContext) {
    let rig = start(cx, RESIDENT);
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    rig.record(cx, &uid);
    set_config(cx, "startInTray", true);
    cx.update(state::request_quit);
    quits(&rig, cx);
    cx.update(|cx| {
        for window in cx.windows() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    });
    cx.run_until_parked();

    rig.plug.lock_keyboard();
    let next_dir = rig.copy_user_data();
    let plug = rig.plug.clone();
    let mut next = launch_program(cx, next_dir, plug, Answer::Shown);
    next.wait(cx, "the window for the unlock", |_, cx| has_window(cx));
    next.adopt_window(cx);
    next.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    next.plug.hold_unlock_keys();
    next.wait(cx, "the window hidden again", |_, cx| cx.update(|cx| state::is_hidden(cx)));
    assert!(next.plug.unlocked());
    assert!(!cx.update(|cx| is_quitting(cx)));
    assert_eq!(*next.os.visible.borrow(), [false]);
    send(&next, cx, Inbound::SecondLaunch);
    assert!(!cx.update(|cx| state::is_hidden(cx)));
    assert_eq!(*next.os.visible.borrow(), [false, true]);
    assert_eq!(windows(cx), 1);
}
