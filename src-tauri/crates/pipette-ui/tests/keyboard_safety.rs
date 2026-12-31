// SPDX-License-Identifier: GPL-2.0-or-later
//! Nothing is written by accident: a drop counts only on a visible key, a
//! keyboard that stops allowing a change stops a press on its way to one, and
//! a drag always ends.

mod common;
mod keyboard_support;

use common::init;
use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, TestAppContext, point, px};
use keyboard_support::*;
use pipette_ui::keyboard::{AuxButton, KeyboardEvent, Part};

const LEFT: Option<MouseButton> = Some(MouseButton::Left);

/// What a drag that ends without a swap reports.
fn started_and_ended() -> [KeyboardEvent; 2] {
    [KeyboardEvent::DragStart { from: PLAIN }, KeyboardEvent::DragEnd]
}

#[gpui_kit::test]
fn a_covered_key_takes_no_hover_click_or_drop(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    kb.change(cx, |screen| screen.covered = true);
    let under = kb.at(cx, SECOND, Part::Outer);
    kb.click(cx, under);
    assert_eq!(kb.events(cx), []);

    let at = kb.drag(cx, PLAIN, SECOND);
    assert_eq!(kb.read(cx, |view| view.dragging()), Some((PLAIN, None)));
    kb.up(cx, at, MouseButton::Left);
    assert_eq!(acts(kb.events(cx)), started_and_ended());
}

#[gpui_kit::test]
fn a_clipped_key_takes_no_click_or_drop(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    // The pane now ends below the first row of keys.
    kb.change(cx, |screen| screen.height = 60.);
    let clipped = kb.at(cx, TURNED, Part::Outer);
    kb.click(cx, clipped);
    assert_eq!(kb.events(cx), []);

    let at = kb.drag(cx, PLAIN, TURNED);
    assert_eq!(kb.read(cx, |view| view.dragging()), Some((PLAIN, None)));
    kb.up(cx, at, MouseButton::Left);
    assert_eq!(acts(kb.events(cx)), started_and_ended());
}

#[gpui_kit::test]
fn a_keyboard_that_stops_allowing_swaps_stops_a_press_too(cx: &mut TestAppContext) {
    init(cx);
    for read_only in [true, false] {
        let kb = Kb::open(cx, props());
        let (a, b) = (kb.at(cx, PLAIN, Part::Outer), kb.at(cx, SECOND, Part::Outer));
        kb.down(cx, a, MouseButton::Left);
        kb.set_props(cx, |props| {
            props.options.read_only = read_only;
            props.options.drag_swap = read_only;
        });
        kb.move_to(cx, b, LEFT);
        assert_eq!(kb.read(cx, |view| view.dragging()), None);
        kb.up(cx, b, MouseButton::Left);
        assert_eq!(acts(kb.events(cx)), [background()], "read_only {read_only}");
        // Allowing it again does not revive the press.
        kb.down(cx, a, MouseButton::Left);
        kb.set_props(cx, |props| props.options.drag_swap = false);
        kb.set_props(cx, |props| {
            props.options.read_only = false;
            props.options.drag_swap = true;
        });
        kb.move_to(cx, b, LEFT);
        assert_eq!(kb.read(cx, |view| view.dragging()), None);
    }
}

#[gpui_kit::test]
fn a_drag_ends_the_hover_and_the_release_starts_it_again(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let at = kb.drag(cx, PLAIN, SECOND);
    let events = kb.events(cx);
    let started = kb.hover_start(cx, PLAIN, Part::Outer);
    assert_eq!(events[0], started);
    assert_eq!(events[2..], [KeyboardEvent::HoverEnd, KeyboardEvent::DragStart { from: PLAIN }]);
    assert_eq!(kb.read(cx, |view| view.hovered()), None);
    kb.up(cx, at, MouseButton::Left);
    let over = kb.hover_start(cx, SECOND, Part::Outer);
    let swap = KeyboardEvent::Swap { from: PLAIN, to: SECOND };
    assert_eq!(kb.events(cx), [KeyboardEvent::DragEnd, swap, over.clone()]);

    // After Escape the release does the same.
    kb.drag(cx, PLAIN, SECOND);
    kb.ui.press(cx, "escape");
    kb.events(cx);
    kb.up(cx, at, MouseButton::Left);
    assert_eq!(kb.events(cx), [over]);
}

#[gpui_kit::test]
fn a_keyboard_that_goes_away_ends_its_drag_and_hover(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let at = kb.drag(cx, PLAIN, SECOND);
    kb.events(cx);
    kb.change(cx, |screen| screen.shown = false);
    assert_eq!(kb.events(cx), [KeyboardEvent::DragEnd]);
    assert_eq!(kb.read(cx, |view| view.dragging()), None);
    kb.up(cx, at, MouseButton::Left);
    kb.change(cx, |screen| screen.shown = true);
    assert_eq!(kb.events(cx), []);

    kb.move_to(cx, at, None);
    kb.events(cx);
    kb.change(cx, |screen| screen.shown = false);
    assert_eq!(kb.events(cx), [KeyboardEvent::HoverEnd]);
}

#[gpui_kit::test]
fn an_owner_hiding_the_keyboard_ends_its_drag(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let at = kb.drag(cx, PLAIN, SECOND);
    kb.events(cx);
    let view = kb.view(cx);
    kb.ui.with(cx, |window, cx| view.update(cx, |view, cx| view.hide(window, cx)));
    assert_eq!(kb.events(cx), [KeyboardEvent::DragEnd]);
    kb.up(cx, at, MouseButton::Left);
    assert_eq!(acts(kb.events(cx)), []);
}

#[gpui_kit::test]
fn another_button_leaves_a_left_press_and_a_drag_alone(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let (a, b) = (kb.at(cx, PLAIN, Part::Outer), kb.at(cx, SECOND, Part::Outer));
    kb.move_to(cx, a, None);
    kb.down(cx, a, MouseButton::Left);
    kb.down(cx, a, MouseButton::Right);
    kb.up(cx, a, MouseButton::Right);
    kb.up(cx, a, MouseButton::Left);
    let events = acts(kb.events(cx));
    assert!(matches!(events[0], KeyboardEvent::AuxClick { button: AuxButton::Right, .. }), "{events:?}");
    assert_eq!(events[1..], [kb.clicked(cx, PLAIN, Part::Outer)]);

    kb.drag(cx, PLAIN, SECOND);
    kb.events(cx);
    // A right button press does not click while a keycode is dragged, and a
    // platform may then report it as the button held.
    let modifiers = Modifiers::default();
    let button = MouseButton::Right;
    kb.dispatch(cx, MouseDownEvent { button, position: b, modifiers, click_count: 1, first_mouse: false });
    kb.dispatch(cx, MouseMoveEvent { position: b, pressed_button: Some(button), modifiers });
    kb.up(cx, b, MouseButton::Right);
    kb.move_to(cx, b + point(px(2.), px(0.)), None);
    assert_eq!(kb.read(cx, |view| view.dragging()), Some((PLAIN, Some(SECOND))));
    assert_eq!(kb.events(cx), []);
    kb.up(cx, b, MouseButton::Left);
    assert_eq!(
        acts(kb.events(cx))[..2],
        [KeyboardEvent::DragEnd, KeyboardEvent::Swap { from: PLAIN, to: SECOND }]
    );
}
