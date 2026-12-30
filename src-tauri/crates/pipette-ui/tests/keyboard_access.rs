// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard widget without a pointer: the focused cursor, and the buttons
//! a screen reader sees.

mod common;
mod keyboard_support;

use common::init;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, Role, TestAppContext, VisualTestContext};
use keyboard_support::*;
use pipette_ui::keyboard::{ClickModifiers, KeyboardEvent, Part, Slot};

fn clicked(slot: Slot, part: Part, ctrl: bool, shift: bool) -> KeyboardEvent {
    KeyboardEvent::Click { slot, part, modifiers: ClickModifiers { ctrl, shift } }
}

#[gpui_kit::test]
fn arrows_move_a_cursor_and_enter_clicks(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    kb.ui.press(cx, "tab");
    assert!(kb.ui.focused(cx, "kb"));
    let cursor = |cx: &mut TestAppContext| kb.read(cx, |view| view.cursor());
    kb.ui.press(cx, "home");
    assert_eq!(cursor(cx), Some(PLAIN));
    for (key, slot) in [("right", SECOND), ("right", MASKED), ("left", SECOND), ("down", TURNED)] {
        kb.ui.press(cx, key);
        assert_eq!(cursor(cx), Some(slot), "{key}");
    }
    kb.ui.press(cx, "end");
    assert_eq!(cursor(cx), Some(TURNED_WIDE), "the lowest key");
    kb.ui.press(cx, "home");
    kb.ui.press(cx, "left");
    assert_eq!(cursor(cx), Some(PLAIN), "nothing lies further left");
    assert_eq!(kb.events(cx), []);

    kb.ui.press(cx, "home");
    kb.ui.press(cx, "right");
    kb.ui.press(cx, "right");
    kb.ui.press(cx, "enter");
    kb.ui.press(cx, "alt-enter");
    kb.ui.press(cx, "ctrl-space");
    kb.ui.press(cx, "shift-enter");
    let clicks = [
        clicked(MASKED, Part::Outer, false, false),
        clicked(MASKED, Part::Inner, false, false),
        clicked(MASKED, Part::Outer, true, false),
        clicked(MASKED, Part::Outer, false, true),
    ];
    assert_eq!(acts(kb.events(cx)), clicks);
    kb.ui.press(cx, "f2");
    let bounds = kb.read(cx, |view| view.key_bounds(MASKED)).expect("drawn");
    let double = KeyboardEvent::DoubleClick { slot: MASKED, part: Part::Outer, bounds };
    assert_eq!(acts(kb.events(cx)), [double]);
}

#[gpui_kit::test]
fn the_cursor_starts_on_the_selected_key(cx: &mut TestAppContext) {
    init(cx);
    let mut selected = props();
    selected.marks.selected = Some(ISO);
    let kb = Kb::open(cx, selected);
    kb.ui.press(cx, "tab");
    kb.ui.press(cx, "enter");
    assert_eq!(acts(kb.events(cx)), [clicked(ISO, Part::Outer, false, false)]);
}

#[gpui_kit::test]
fn a_read_only_keyboard_is_no_tab_stop(cx: &mut TestAppContext) {
    init(cx);
    let mut read_only = props();
    read_only.options.read_only = true;
    let kb = Kb::open(cx, read_only);
    kb.ui.press(cx, "tab");
    kb.ui.press(cx, "enter");
    assert_eq!(kb.events(cx), []);
}

#[gpui_kit::test]
fn a_screen_reader_finds_a_button_for_every_key(cx: &mut TestAppContext) {
    init(cx);
    let mut selected = props();
    selected.marks.selected = Some(SECOND);
    let kb = Kb::open(cx, selected);
    let node = |index: usize| ElementId::from(("key", index));
    let found =
        |cx: &mut TestAppContext, index: usize| kb.ui.with(cx, |window, _| window.try_find(node(index)));
    // The buttons cost nothing while no screen reader listens.
    assert!(found(cx, 0).is_none());
    VisualTestContext::from_window(kb.ui.window.into(), cx).simulate_accessibility_activation();
    kb.ui.frame(cx);

    let group = kb.ui.find(cx, "kb");
    assert_eq!((group.role(), group.label()), (Some(Role::Group), Some("Keymap")));
    let first = found(cx, 0).expect("a button");
    assert_eq!((first.role(), first.label()), (Some(Role::Button), Some("Esc")));
    assert_eq!(found(cx, 2).expect("a button").label(), Some("LT 1 Space"));
    assert_eq!(found(cx, 1).expect("a button").selected(), Some(true));
    let count = kb.read(cx, |view| view.scene().shapes.len());
    assert!(found(cx, count - 1).is_some() && found(cx, count).is_none());
    // Each button lies over its key.
    let bounds = kb.read(cx, |view| view.key_bounds(PLAIN)).expect("drawn");
    assert!((first.bounds().center().x - bounds.center().x).abs() < gpui_kit::px(1.));
}
