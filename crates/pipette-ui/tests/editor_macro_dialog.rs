// SPDX-License-Identifier: GPL-2.0-or-later
//! The macro dialog in headless windows: adding and picking, typing, Save and
//! its unlock, the memory limit, recording, the text form and buffers that
//! change from outside.

mod common;
mod picker_support;

use std::sync::Arc;
use std::time::Duration;

use common::part;
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, Capslock, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, ModifiersChangedEvent,
    TestAppContext, Window, point, px,
};
use picker_support::{Fixture, Shown, show, table};
use pipette_keyboard_data::MacroAction;
use pipette_ui::editors::macros::{MacroDialog, MacroDialogEvent, MacroDialogProps};
use pipette_ui::picker::PickerProps;

type Ui = Fixture<Shown<MacroDialog, MacroDialogEvent>>;

fn props(buffer: &[u8], size: usize) -> MacroDialogProps {
    MacroDialogProps {
        session: 1,
        index: 0,
        count: 2,
        buffer_size: size,
        vial_protocol: 6,
        buffer: buffer.iter().map(|&b| f64::from(b)).collect::<Vec<_>>().into(),
        picker: PickerProps::new(table()),
        layers: 4,
        quick_select: false,
        auto_advance: false,
        unlocked: true,
        dummy: false,
        favorites: None,
    }
}

fn dialog(props: MacroDialogProps, window: &mut Window, cx: &mut App) -> Entity<MacroDialog> {
    cx.new(|cx| MacroDialog::new(props, window, cx))
}

macro_rules! open {
    ($cx:expr, $props:expr) => {{
        let ui: Ui = show($cx, (1400., 1000.), |window, cx| dialog($props, window, cx));
        ui.with($cx, |window, _| window.activate_window());
        ui.frame($cx);
        ui
    }};
}

/// Two empty macros.
fn empty() -> MacroDialogProps {
    props(&[0, 0], 900)
}

fn give(cx: &mut TestAppContext, ui: &Ui, change: impl FnOnce(&mut MacroDialogProps)) {
    ui.change(cx, |dialog, window, cx| {
        let mut props = dialog.props().clone();
        change(&mut props);
        dialog.set_props(props, window, cx);
    });
}

fn actions(cx: &mut TestAppContext, ui: &Ui) -> Vec<MacroAction> {
    let view = ui.view(cx);
    ui.with(cx, |_, cx| view.read(cx).editor().actions().to_vec())
}

fn editing(cx: &mut TestAppContext, ui: &Ui) -> bool {
    let view = ui.view(cx);
    ui.with(cx, |_, cx| view.read(cx).editor().selected().is_some())
}

/// The events other than the notes of a change.
fn asked(cx: &mut TestAppContext, ui: &Ui) -> Vec<MacroDialogEvent> {
    ui.take(cx).into_iter().filter(|event| *event != MacroDialogEvent::Changed).collect()
}

/// The start of the buffer a Save wrote.
fn saved(events: &[MacroDialogEvent], length: usize) -> Vec<u8> {
    match events {
        [MacroDialogEvent::Save(write)] => write.buffer[..length].to_vec(),
        other => panic!("{other:?}"),
    }
}

/// Adds an action: the kinds in the order text, tap, down, up, delay.
fn add(cx: &mut TestAppContext, ui: &Ui, kind: usize) {
    ui.press_id(cx, "macro-add-action");
    ui.with(cx, |window, cx| {
        // The first entry of the list is its name.
        let option = format!("option-{}", kind + 1);
        window.click(pipette_ui::components::child_id(&"macro-add-action".into(), option), cx);
    });
    ui.frame(cx);
}

fn retype(cx: &mut TestAppContext, ui: &Ui, id: &str, text: &str) {
    ui.press_id(cx, id);
    ui.press(cx, "secondary-a");
    ui.type_text(cx, text);
}

#[gpui_kit::test]
fn a_tap_is_added_picked_and_saved(cx: &mut TestAppContext) {
    let ui = open!(cx, empty());
    assert_eq!(ui.label_of(cx, "macro-memory").as_deref(), Some("Memory: 2 / 900 bytes"));
    add(cx, &ui, 1);
    assert!(editing(cx, &ui));
    assert!(!ui.has(cx, "macro-modal-close"));
    ui.press_id(cx, "pick-KC_A");
    assert_eq!(actions(cx, &ui), [MacroAction::Tap(vec![4])]);
    // Save ends the pick first, then writes.
    ui.press_id(cx, "macro-save");
    assert!(!editing(cx, &ui));
    assert_eq!(asked(cx, &ui), []);
    ui.press_id(cx, "macro-save");
    assert_eq!(saved(&asked(cx, &ui), 6), [1, 1, 4, 0, 0, 0]);
}

#[gpui_kit::test]
fn escape_reverts_the_pick_and_then_closes(cx: &mut TestAppContext) {
    let ui = open!(cx, empty());
    add(cx, &ui, 1);
    ui.press_id(cx, "pick-KC_A");
    ui.press(cx, "escape");
    assert!(!editing(cx, &ui));
    assert_eq!(actions(cx, &ui), []);
    assert_eq!(asked(cx, &ui), []);
    ui.press(cx, "escape");
    assert_eq!(asked(cx, &ui), [MacroDialogEvent::Close]);
}

#[gpui_kit::test]
fn text_and_delay_are_typed_into_their_rows(cx: &mut TestAppContext) {
    let ui = open!(cx, empty());
    add(cx, &ui, 0);
    retype(cx, &ui, "macro-text-0", "hi there");
    assert_eq!(actions(cx, &ui), [MacroAction::Text("hi there".into())]);
    add(cx, &ui, 4);
    retype(cx, &ui, "macro-delay-1", "12.9");
    assert_eq!(actions(cx, &ui)[1], MacroAction::Delay(12.));
    let shown = ui.with(cx, |window, _| window.find("macro-delay-1").value().map(str::to_owned));
    assert_eq!(shown.as_deref(), Some("12"));
    // Nothing is left of a deleted row.
    ui.press_id(cx, "macro-delete-0");
    assert_eq!(actions(cx, &ui), [MacroAction::Delay(12.)]);
    let shown = ui.with(cx, |window, _| window.find("macro-delay-0").value().map(str::to_owned));
    assert_eq!(shown.as_deref(), Some("12"));
}

#[gpui_kit::test]
fn macros_that_do_not_fit_are_not_saved(cx: &mut TestAppContext) {
    // "abcd", its 0 and the 0 of the other macro fill six bytes.
    let ui = open!(cx, props(&[0, 0], 6));
    add(cx, &ui, 0);
    retype(cx, &ui, "macro-text-0", "abcd");
    assert!(!ui.has(cx, "macro-note-0"));
    ui.press_id(cx, "macro-save");
    assert_eq!(saved(&asked(cx, &ui), 6), *b"abcd\0\0");
    retype(cx, &ui, "macro-text-0", "abcde");
    assert!(ui.label_of(cx, "macro-note-0").is_some_and(|note| note.contains("do not fit")));
    ui.press_id(cx, "macro-save");
    assert_eq!(asked(cx, &ui), []);
}

#[gpui_kit::test]
fn a_file_is_saved_whatever_its_macros_take(cx: &mut TestAppContext) {
    let ui = open!(cx, MacroDialogProps { dummy: true, ..props(&[0, 0], 2) });
    add(cx, &ui, 0);
    retype(cx, &ui, "macro-text-0", "abcd");
    assert!(!ui.has(cx, "macro-note-0"));
    ui.press_id(cx, "macro-save");
    assert_eq!(saved(&asked(cx, &ui), 6), *b"abcd\0\0");
}

#[gpui_kit::test]
fn a_locked_keyboard_is_asked_to_unlock_and_then_written(cx: &mut TestAppContext) {
    let ui = open!(cx, MacroDialogProps { unlocked: false, ..empty() });
    add(cx, &ui, 0);
    retype(cx, &ui, "macro-text-0", "x");
    ui.press_id(cx, "macro-save");
    assert_eq!(asked(cx, &ui), [MacroDialogEvent::UnlockRequired]);
    give(cx, &ui, |props| props.unlocked = true);
    assert_eq!(saved(&asked(cx, &ui), 3), [b'x', 0, 0]);
}

#[gpui_kit::test]
fn a_buffer_changed_outside_keeps_unsaved_actions(cx: &mut TestAppContext) {
    let ui = open!(cx, props(b"a\0b\0", 900));
    retype(cx, &ui, "macro-text-0", "mine");
    give(cx, &ui, |props| props.buffer = Arc::from([120., 0., 121., 0.]));
    assert_eq!(actions(cx, &ui), [MacroAction::Text("mine".into())]);
    ui.press_id(cx, "macro-save");
    assert_eq!(saved(&asked(cx, &ui), 7), *b"mine\0y\0");
}

#[gpui_kit::test]
fn a_macro_with_hidden_content_says_so_and_only_clears(cx: &mut TestAppContext) {
    let ui = open!(cx, props(&[1, 9, 0, 0], 900));
    assert!(ui.label_of(cx, "macro-note-0").is_some_and(|note| note.contains("01 09")));
    ui.press_id(cx, "macro-text-editor-btn");
    assert!(!ui.has(cx, "macro-text-editor-apply"));
    ui.press_id(cx, "macro-clear");
    ui.press_id(cx, "macro-clear");
    assert!(!ui.has(cx, "macro-note-0"));
    ui.press_id(cx, "macro-save");
    assert_eq!(saved(&asked(cx, &ui), 2), [0, 0]);
}

fn key(cx: &mut TestAppContext, ui: &Ui, name: &'static str, down: bool) {
    let keystroke = Keystroke::parse(name).expect("a keystroke");
    ui.with(cx, |window, cx| {
        if down {
            let event = KeyDownEvent { keystroke, is_held: false, prefer_character_input: false };
            // The keystroke as the platform gives it, seen by the interceptors.
            window.dispatch_keystroke(event.keystroke, cx);
        } else {
            window.dispatch_event(gpui_kit::InputEvent::to_platform_input(KeyUpEvent { keystroke }), cx);
        }
    });
    ui.frame(cx);
}

#[gpui_kit::test]
fn recording_takes_every_key_until_stopped(cx: &mut TestAppContext) {
    let ui = open!(cx, empty());
    ui.press_id(cx, "macro-record");
    assert!(!ui.has(cx, "macro-modal-close"));
    key(cx, &ui, "a", true);
    key(cx, &ui, "a", false);
    // Escape and Enter are keys like any other while recording.
    key(cx, &ui, "escape", true);
    key(cx, &ui, "escape", false);
    key(cx, &ui, "enter", true);
    key(cx, &ui, "enter", false);
    ui.with(cx, |window, cx| {
        window.click_at(part("macro-modal", "backdrop"), point(px(5.), px(5.)), cx);
    });
    ui.frame(cx);
    assert_eq!(asked(cx, &ui), []);
    assert_eq!(actions(cx, &ui), []);
    ui.press_id(cx, "macro-record");
    assert_eq!(
        actions(cx, &ui),
        [MacroAction::Text("a".into()), MacroAction::Tap(vec![0x29]), MacroAction::Tap(vec![0x28])]
    );
    // Keys are the dialog's own again.
    key(cx, &ui, "escape", true);
    assert_eq!(asked(cx, &ui), [MacroDialogEvent::Close]);
}

#[gpui_kit::test]
fn a_long_press_is_recorded_as_down_and_up(cx: &mut TestAppContext) {
    let ui = open!(cx, empty());
    ui.press_id(cx, "macro-record");
    key(cx, &ui, "a", true);
    ui.advance(cx, Duration::from_millis(300));
    key(cx, &ui, "a", false);
    ui.press_id(cx, "macro-record");
    assert_eq!(actions(cx, &ui), [MacroAction::Down(vec![4]), MacroAction::Up(vec![4])]);
}

/// Caps Lock is told by its state, not as a key.
#[gpui_kit::test]
fn a_press_of_caps_lock_is_recorded_from_its_state(cx: &mut TestAppContext) {
    let ui = open!(cx, empty());
    let caps = |cx: &mut TestAppContext, modifiers: Modifiers, on: bool| {
        gpui_kit::VisualTestContext::from_window(ui.window.into(), cx)
            .simulate_event(ModifiersChangedEvent { modifiers, capslock: Capslock { on } });
        ui.frame(cx);
    };
    ui.press_id(cx, "macro-record");
    caps(cx, Modifiers::none(), true);
    caps(cx, Modifiers::none(), false);
    // A state that differs as a modifier changes was changed elsewhere.
    caps(cx, Modifiers::shift(), true);
    caps(cx, Modifiers::none(), true);
    // So was one first told after the window was away.
    gpui_kit::VisualTestContext::from_window(ui.window.into(), cx).deactivate_window();
    ui.frame(cx);
    ui.with(cx, |window, _| window.activate_window());
    ui.frame(cx);
    caps(cx, Modifiers::none(), false);
    ui.press_id(cx, "macro-record");
    let tap = |code| MacroAction::Tap(vec![code]);
    assert_eq!(actions(cx, &ui), [tap(0x39), tap(0x39), tap(0xe1)]);
}

/// macOS reports no release of a key while Command is held.
#[gpui_kit::test]
fn a_release_of_command_closes_the_keys_whose_releases_never_came(cx: &mut TestAppContext) {
    let ui = open!(cx, empty());
    let command = |cx: &mut TestAppContext, held: bool| {
        let modifiers = if held { Modifiers::command() } else { Modifiers::none() };
        gpui_kit::VisualTestContext::from_window(ui.window.into(), cx).simulate_modifiers_change(modifiers);
        ui.frame(cx);
    };
    ui.press_id(cx, "macro-record");
    for _ in 0..2 {
        command(cx, true);
        key(cx, &ui, "cmd-v", true);
        command(cx, false);
    }
    ui.press_id(cx, "macro-record");
    let shortcut = [MacroAction::Down(vec![0xe3]), MacroAction::Tap(vec![0x19]), MacroAction::Up(vec![0xe3])];
    assert_eq!(actions(cx, &ui), [shortcut.clone(), shortcut].concat());
}

#[gpui_kit::test]
fn keys_held_when_the_window_loses_the_focus_are_closed(cx: &mut TestAppContext) {
    let ui = open!(cx, empty());
    ui.press_id(cx, "macro-record");
    key(cx, &ui, "a", true);
    gpui_kit::VisualTestContext::from_window(ui.window.into(), cx).deactivate_window();
    ui.frame(cx);
    let view = ui.view(cx);
    assert!(ui.with(cx, |_, cx| view.read(cx).recording()));
    // Its release went elsewhere, so the next press is a new one.
    ui.with(cx, |window, _| window.activate_window());
    ui.frame(cx);
    key(cx, &ui, "a", true);
    key(cx, &ui, "a", false);
    ui.press_id(cx, "macro-record");
    assert_eq!(actions(cx, &ui), [MacroAction::Text("aa".into())]);
}

#[gpui_kit::test]
fn the_text_form_is_applied_only_when_it_reads(cx: &mut TestAppContext) {
    let ui = open!(cx, props(b"a\0\0", 900));
    ui.press_id(cx, "macro-text-editor-btn");
    let replace = |cx: &mut TestAppContext, text: &str| {
        let view = ui.view(cx);
        ui.with(cx, |window, cx| {
            let input = view.read(cx).text_input().expect("open").clone();
            input.update(cx, |input, cx| input.focus(window, cx));
        });
        ui.press(cx, "secondary-a");
        ui.type_text(cx, text);
    };
    replace(cx, r#"[["tap","KC_NOPE"]]"#);
    let error = ui.label_of(cx, "macro-text-editor-error");
    assert_eq!(error.as_deref(), Some("Unknown keycode: KC_NOPE"));
    ui.press_id(cx, "macro-text-editor-apply");
    assert_eq!(actions(cx, &ui), [MacroAction::Text("a".into())]);
    // Cancel keeps the macro.
    ui.press_id(cx, "macro-text-editor-cancel");
    assert!(!ui.has(cx, "macro-text-editor-apply"));
    ui.press_id(cx, "macro-text-editor-btn");
    replace(cx, r#"[["delay",5]]"#);
    ui.press_id(cx, "macro-text-editor-apply");
    assert_eq!(actions(cx, &ui), [MacroAction::Delay(5.)]);
}

/// What is typed or pasted on opening replaces the whole text.
#[gpui_kit::test]
fn the_text_form_opens_with_all_of_it_selected(cx: &mut TestAppContext) {
    let ui = open!(cx, props(b"a\0\0", 900));
    ui.press_id(cx, "macro-text-editor-btn");
    ui.type_text(cx, r#"[["delay",5]]"#);
    ui.press_id(cx, "macro-text-editor-apply");
    assert_eq!(actions(cx, &ui), [MacroAction::Delay(5.)]);
}
