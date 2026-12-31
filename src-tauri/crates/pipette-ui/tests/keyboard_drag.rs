// SPDX-License-Identifier: GPL-2.0-or-later
//! Dragging a keycode onto another slot.

mod common;
mod keyboard_support;

use std::sync::Arc;

use common::init;
use gpui_kit::{Modifiers, MouseButton, Pixels, Point, TestAppContext, point, px};
use keyboard_support::*;
use pipette_ui::keyboard::{ClickModifiers, KeyboardEvent, Part};

const LEFT: Option<MouseButton> = Some(MouseButton::Left);

/// Presses at `from` and moves to `to` with the button held.
fn drag(kb: &Kb, cx: &mut TestAppContext, from: Point<Pixels>, to: Point<Pixels>) {
    kb.down(cx, from, MouseButton::Left);
    kb.move_to(cx, to, LEFT);
}

#[gpui_kit::test]
fn a_short_movement_is_a_click_and_a_longer_one_a_drag(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let at = kb.at(cx, PLAIN, Part::Outer);
    drag(&kb, cx, at, at + point(px(4.), px(0.)));
    assert_eq!(kb.read(cx, |view| view.dragging()), None);
    kb.up(cx, at + point(px(4.), px(0.)), MouseButton::Left);
    let clicked = kb.clicked(cx, PLAIN, Part::Outer);
    assert_eq!(acts(kb.events(cx)), [clicked]);

    drag(&kb, cx, at, at + point(px(3.), px(3.)));
    assert_eq!(kb.read(cx, |view| view.dragging()), Some((PLAIN, Some(PLAIN))));
    assert_eq!(acts(kb.events(cx)), [KeyboardEvent::DragStart { from: PLAIN }]);
    // Released where it started: no swap and no click.
    kb.up(cx, at, MouseButton::Left);
    assert_eq!(acts(kb.events(cx)), [KeyboardEvent::DragEnd]);
    assert_eq!(kb.read(cx, |view| view.dragging()), None);
}

#[gpui_kit::test]
fn releasing_over_another_slot_swaps(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    for (from, to) in [(PLAIN, TURNED_WIDE), (TURNED, ISO), (ISO, CCW), (CW, MASKED)] {
        let (a, b) = (kb.at(cx, from, Part::Outer), kb.at(cx, to, Part::Outer));
        drag(&kb, cx, a, b);
        assert_eq!(kb.read(cx, |view| view.dragging()), Some((from, Some(to))));
        kb.up(cx, b, MouseButton::Left);
        let done =
            [KeyboardEvent::DragStart { from }, KeyboardEvent::DragEnd, KeyboardEvent::Swap { from, to }];
        assert_eq!(acts(kb.events(cx)), done);
    }
    // Over nothing, and outside the widget, there is no target.
    let a = kb.at(cx, PLAIN, Part::Outer);
    for away in [point(px(20.), px(20.)), point(px(880.), px(690.))] {
        drag(&kb, cx, a, away);
        assert_eq!(kb.read(cx, |view| view.dragging()), Some((PLAIN, None)));
        kb.up(cx, away, MouseButton::Left);
        assert_eq!(acts(kb.events(cx)), [KeyboardEvent::DragStart { from: PLAIN }, KeyboardEvent::DragEnd]);
    }
}

#[gpui_kit::test]
fn escape_cancels_a_drag_and_goes_no_further(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let (a, b) = (kb.at(cx, PLAIN, Part::Outer), kb.at(cx, SECOND, Part::Outer));
    drag(&kb, cx, a, b);
    assert_eq!(acts(kb.events(cx)), [KeyboardEvent::DragStart { from: PLAIN }]);
    kb.ui.press(cx, "escape");
    assert_eq!(acts(kb.events(cx)), [KeyboardEvent::DragEnd]);
    assert_eq!(kb.read(cx, |view| view.dragging()), None);
    // Moving on does not start it again, and the release is no click.
    kb.move_to(cx, b + point(px(10.), px(0.)), LEFT);
    kb.up(cx, b, MouseButton::Left);
    assert_eq!(acts(kb.events(cx)), []);
}

#[gpui_kit::test]
fn a_new_layout_cancels_a_drag(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let (a, b) = (kb.at(cx, PLAIN, Part::Outer), kb.at(cx, SECOND, Part::Outer));
    drag(&kb, cx, a, b);
    kb.events(cx);
    // Other states and other legends do not end it.
    kb.set_props(cx, |props| {
        props.marks.pressed = set(&[ISO]);
        props.legends = Arc::default();
    });
    assert_eq!(kb.read(cx, |view| view.dragging()), Some((PLAIN, Some(SECOND))));
    kb.set_props(cx, |props| props.scale = 1.2);
    assert_eq!(kb.read(cx, |view| view.dragging()), None);
    assert_eq!(acts(kb.events(cx)), [KeyboardEvent::DragEnd]);
    kb.up(cx, b, MouseButton::Left);
    assert_eq!(acts(kb.events(cx)), []);
}

#[gpui_kit::test]
fn a_press_with_a_modifier_or_without_drag_to_swap_does_not_drag(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let (a, b) = (kb.at(cx, PLAIN, Part::Outer), kb.at(cx, SECOND, Part::Outer));
    for modifiers in [Modifiers::control(), Modifiers::shift(), Modifiers::command()] {
        kb.down_with(cx, a, MouseButton::Left, modifiers, 1);
        kb.move_to(cx, b, LEFT);
        assert_eq!(kb.read(cx, |view| view.dragging()), None);
        kb.up_with(cx, b, MouseButton::Left, modifiers, 1);
    }
    kb.set_props(cx, |props| props.options.drag_swap = false);
    drag(&kb, cx, a, b);
    assert_eq!(kb.read(cx, |view| view.dragging()), None);
    kb.up(cx, b, MouseButton::Left);
    // Released over another key: clicks no key takes, with their modifiers.
    let background =
        |ctrl, shift| KeyboardEvent::BackgroundClick { modifiers: ClickModifiers { ctrl, shift } };
    let expected =
        [background(true, false), background(false, true), background(true, false), background(false, false)];
    assert_eq!(acts(kb.events(cx)), expected);
}
