// SPDX-License-Identifier: GPL-2.0-or-later
//! The hover under a still pointer, and what a double click needs.

mod common;
mod keyboard_support;

use common::init;
use gpui_kit::{Modifiers, MouseButton, Pixels, Point, TestAppContext};
use keyboard_support::*;
use pipette_ui::keyboard::{KeyboardEvent, Part};
use pipette_ui::zoom::set_zoom_factor;

#[gpui_kit::test]
fn the_hover_ends_when_the_keyboard_zooms_or_moves_under_the_pointer(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let at = kb.at(cx, SECOND, Part::Outer);
    for (step, name) in ["zoom", "move", "scale"].into_iter().enumerate() {
        kb.move_to(cx, at, None);
        assert_eq!(kb.events(cx).len(), 1, "{name}: hovering");
        match step {
            0 => kb.ui.with(cx, |_, cx| set_zoom_factor(200, cx)),
            1 => kb.change(cx, |screen| screen.left = 300.),
            _ => kb.set_props(cx, |props| props.scale = 1.5),
        }
        kb.ui.frame(cx);
        assert_eq!(kb.events(cx), [KeyboardEvent::HoverEnd], "{name}");
        assert_eq!(kb.read(cx, |view| view.hovered()), None, "{name}");
        kb.ui.with(cx, |_, cx| set_zoom_factor(100, cx));
        kb.change(cx, |screen| screen.left = ORIGIN);
        kb.set_props(cx, |props| props.scale = 1.);
        kb.events(cx);
    }
}

/// A press and release that the platform counts as the `count`th in a row.
fn nth_click(kb: &Kb, cx: &mut TestAppContext, at: Point<Pixels>, count: usize) {
    kb.move_to(cx, at, None);
    kb.down_with(cx, at, MouseButton::Left, Modifiers::default(), count);
    kb.up_with(cx, at, MouseButton::Left, Modifiers::default(), count);
}

fn doubles(events: Vec<KeyboardEvent>) -> Vec<KeyboardEvent> {
    events.into_iter().filter(|event| matches!(event, KeyboardEvent::DoubleClick { .. })).collect()
}

#[gpui_kit::test]
fn a_double_click_needs_both_clicks_on_the_same_key_and_part(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let plain = kb.at(cx, PLAIN, Part::Outer);
    let second = kb.at(cx, SECOND, Part::Outer);
    let (outer, inner) = (kb.at(cx, MASKED, Part::Outer), kb.at(cx, MASKED, Part::Inner));
    for (first, then) in [(plain, second), (outer, inner), (inner, outer)] {
        nth_click(&kb, cx, first, 1);
        nth_click(&kb, cx, then, 2);
        assert_eq!(doubles(kb.events(cx)), []);
    }
    // A click on nothing in between starts over, and a third click is none.
    nth_click(&kb, cx, plain, 1);
    let edge = kb.at(cx, PLAIN, Part::Outer) - gpui_kit::point(gpui_kit::px(26.), gpui_kit::px(0.));
    nth_click(&kb, cx, edge, 2);
    nth_click(&kb, cx, plain, 2);
    assert_eq!(doubles(kb.events(cx)), [], "after a click beside the key");

    nth_click(&kb, cx, inner, 1);
    nth_click(&kb, cx, inner, 2);
    nth_click(&kb, cx, inner, 3);
    let double = kb.double_clicked(cx, MASKED, Part::Inner);
    assert_eq!(doubles(kb.events(cx)), [double]);
}

#[gpui_kit::test]
fn the_hover_ends_when_a_press_is_released_outside_without_a_move(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let at = kb.at(cx, PLAIN, Part::Outer);
    kb.move_to(cx, at, None);
    kb.down(cx, at, MouseButton::Left);
    kb.events(cx);
    let outside = gpui_kit::point(gpui_kit::px(1.), gpui_kit::px(1.));
    kb.up(cx, outside, MouseButton::Left);
    assert_eq!(kb.events(cx), [KeyboardEvent::HoverEnd]);
    assert_eq!(kb.read(cx, |view| view.hovered()), None);
}

#[gpui_kit::test]
fn the_hover_of_an_inner_part_ends_when_only_outer_parts_count(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let inner = kb.at(cx, MASKED, Part::Inner);
    kb.move_to(cx, inner, None);
    assert_eq!(kb.events(cx), [kb.hover_start(cx, MASKED, Part::Inner)]);
    kb.set_props(cx, |props| props.options.hover_outer_part_only = true);
    assert_eq!(kb.events(cx), [KeyboardEvent::HoverEnd]);
}
