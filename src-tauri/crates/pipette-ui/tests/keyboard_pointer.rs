// SPDX-License-Identifier: GPL-2.0-or-later
//! Clicks and hover on the keyboard widget.

mod common;
mod keyboard_support;

use common::init;
use gpui_kit::{Modifiers, MouseButton, MouseExitEvent, TestAppContext, point, px};
use keyboard_support::*;
use pipette_layout::geometry::{KEY_UNIT, key_center, key_rotation};
use pipette_ui::keyboard::{AuxButton, ClickModifiers, KeyboardEvent, Part, Slot};
use pipette_ui::zoom::set_zoom_factor;

fn click(slot: Slot, part: Part) -> KeyboardEvent {
    KeyboardEvent::Click { slot, part, modifiers: ClickModifiers::default() }
}

#[gpui_kit::test]
fn every_shape_takes_a_click_where_it_is_drawn(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    for slot in [PLAIN, SECOND, ISO, TURNED, CW] {
        let at = kb.at(cx, slot, Part::Outer);
        kb.click(cx, at);
        assert_eq!(acts(kb.events(cx)), [click(slot, Part::Outer)], "{slot:?}");
    }
    for slot in [MASKED, TURNED_WIDE, CCW] {
        for part in [Part::Outer, Part::Inner] {
            let at = kb.at(cx, slot, part);
            kb.click(cx, at);
            assert_eq!(acts(kb.events(cx)), [click(slot, part)], "{slot:?} {part:?}");
        }
    }
}

#[gpui_kit::test]
fn a_turned_key_is_hit_where_it_is_turned_to(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let (turned, upright) = kb.read(cx, |view| {
        let key = view.props().keys.iter().find(|key| Slot::of(key) == Some(TURNED_WIDE)).expect("key");
        // The far end of the turned key, and the same place without the turn.
        let right = (KEY_UNIT * (key.x + key.width - 0.15), KEY_UNIT * (key.y + 0.2));
        let turned = key_rotation(key, 1.).expect("turned").apply(right);
        assert!(key_center(key, 1.).1 > KEY_UNIT * (key.y + key.height));
        (to_window(view, turned, 1.), to_window(view, right, 1.))
    });
    kb.click(cx, turned);
    assert_eq!(acts(kb.events(cx)), [click(TURNED_WIDE, Part::Outer)]);
    kb.click(cx, upright);
    assert_eq!(acts(kb.events(cx)), [KeyboardEvent::BackgroundClick]);
}

#[gpui_kit::test]
fn the_iso_key_is_one_shape_with_a_notch(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    // Key units: the wide top part runs from x 4 to 5.5 in row 1, the narrow
    // lower part from 4.25 to 5.5 in row 2.
    let at = |cx: &mut TestAppContext, x: f64, y: f64| {
        kb.read(cx, |view| to_window(view, (x * KEY_UNIT, y * KEY_UNIT), 1.))
    };
    for (x, y) in [(4.1, 1.5), (5.3, 1.5), (4.9, 2.5)] {
        let position = at(cx, x, y);
        kb.click(cx, position);
        assert_eq!(acts(kb.events(cx)), [click(ISO, Part::Outer)], "({x}, {y})");
    }
    let notch = at(cx, 4.12, 2.5);
    kb.click(cx, notch);
    assert_eq!(acts(kb.events(cx)), [KeyboardEvent::BackgroundClick]);
}

#[gpui_kit::test]
fn a_press_and_release_on_different_parts_click_the_outer_one(cx: &mut TestAppContext) {
    init(cx);
    let mut options = props();
    options.options.drag_swap = false;
    let kb = Kb::open(cx, options);
    let (outer, inner) = (kb.at(cx, MASKED, Part::Outer), kb.at(cx, MASKED, Part::Inner));
    kb.down(cx, inner, MouseButton::Left);
    let pressed = kb.events(cx);
    assert!(matches!(pressed[..], [KeyboardEvent::Press { slot: MASKED, part: Part::Inner, .. }]));
    kb.up(cx, outer, MouseButton::Left);
    assert_eq!(acts(kb.events(cx)), [click(MASKED, Part::Outer)]);
    // Released over another key: the keys take no click.
    let other = kb.at(cx, PLAIN, Part::Outer);
    kb.down(cx, outer, MouseButton::Left);
    kb.up(cx, other, MouseButton::Left);
    assert_eq!(acts(kb.events(cx)), [KeyboardEvent::BackgroundClick]);
}

#[gpui_kit::test]
fn modifiers_double_click_and_the_other_buttons(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let at = kb.at(cx, PLAIN, Part::Outer);
    for (modifiers, ctrl, shift) in [
        (Modifiers::control(), true, false),
        (Modifiers::command(), true, false),
        (Modifiers::shift(), false, true),
    ] {
        kb.down_with(cx, at, MouseButton::Left, modifiers, 1);
        kb.up_with(cx, at, MouseButton::Left, modifiers, 1);
        let modifiers = ClickModifiers { ctrl, shift };
        let clicked = KeyboardEvent::Click { slot: PLAIN, part: Part::Outer, modifiers };
        assert_eq!(acts(kb.events(cx)), [clicked]);
    }

    kb.click(cx, at);
    kb.down_with(cx, at, MouseButton::Left, Modifiers::default(), 2);
    kb.up_with(cx, at, MouseButton::Left, Modifiers::default(), 2);
    let events = acts(kb.events(cx));
    assert_eq!(events[..2], [click(PLAIN, Part::Outer), click(PLAIN, Part::Outer)]);
    let bounds = kb.read(cx, |view| view.key_bounds(PLAIN)).expect("drawn");
    assert_eq!(events[2], KeyboardEvent::DoubleClick { slot: PLAIN, part: Part::Outer, bounds });
    assert!(contains(bounds, at));

    for (button, aux) in [(MouseButton::Middle, AuxButton::Middle), (MouseButton::Right, AuxButton::Right)] {
        let inner = kb.at(cx, MASKED, Part::Inner);
        kb.down(cx, inner, button);
        kb.up(cx, inner, button);
        let events = kb.events(cx);
        assert!(
            matches!(
                events[..],
                [KeyboardEvent::AuxClick { slot: MASKED, part: Part::Inner, button, .. }] if button == aux
            ),
            "{events:?}"
        );
    }
}

#[gpui_kit::test]
fn hover_names_the_key_and_ends_outside_it(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let (outer, inner) = (kb.at(cx, MASKED, Part::Outer), kb.at(cx, MASKED, Part::Inner));
    kb.move_to(cx, outer, None);
    let bounds = kb.read(cx, |view| view.key_bounds(MASKED)).expect("drawn");
    let start = KeyboardEvent::HoverStart { slot: MASKED, part: Part::Outer, bounds };
    assert_eq!(kb.events(cx), std::slice::from_ref(&start));
    // The inner rectangle is the same key.
    kb.move_to(cx, inner, None);
    assert_eq!(kb.events(cx), []);
    kb.move_to(cx, point(px(5.), px(5.)), None);
    assert_eq!(kb.events(cx), [KeyboardEvent::HoverEnd]);
    assert_eq!(kb.read(cx, |view| view.hovered()), None);

    // The pointer leaves the window.
    kb.move_to(cx, outer, None);
    assert_eq!(kb.events(cx), std::slice::from_ref(&start));
    let exit = MouseExitEvent {
        position: point(px(-1.), px(-1.)),
        pressed_button: None,
        modifiers: Default::default(),
    };
    kb.dispatch(cx, exit);
    assert_eq!(kb.events(cx), [KeyboardEvent::HoverEnd]);

    // Only the outer part counts.
    kb.set_props(cx, |props| props.options.hover_outer_part_only = true);
    kb.move_to(cx, outer, None);
    assert_eq!(kb.events(cx), std::slice::from_ref(&start));
    kb.move_to(cx, inner, None);
    assert_eq!(kb.events(cx), [KeyboardEvent::HoverEnd]);
    kb.move_to(cx, outer, None);
    assert_eq!(kb.events(cx), [start]);
}

#[gpui_kit::test]
fn a_read_only_keyboard_takes_no_click_but_names_its_encoders(cx: &mut TestAppContext) {
    init(cx);
    let mut read_only = props();
    read_only.options.read_only = true;
    let kb = Kb::open(cx, read_only);
    let at = kb.at(cx, PLAIN, Part::Outer);
    kb.move_to(cx, at, None);
    assert_eq!(kb.events(cx), []);
    kb.click(cx, at);
    assert_eq!(acts(kb.events(cx)), [KeyboardEvent::BackgroundClick]);
    let turn = kb.at(cx, CW, Part::Outer);
    kb.move_to(cx, turn, None);
    assert!(matches!(kb.events(cx)[..], [KeyboardEvent::HoverStart { slot: CW, .. }]));
}

#[gpui_kit::test]
fn the_zoom_and_the_scale_move_the_targets_with_the_keys(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let size = kb.ui.find(cx, "kb").bounds().size;
    let before = kb.read(cx, |view| view.stats());
    kb.ui.with(cx, |_, cx| set_zoom_factor(150, cx));
    kb.ui.frame(cx);
    let zoomed = kb.ui.find(cx, "kb").bounds().size;
    assert!((zoomed.width - size.width * 1.5).abs() < px(1.), "{size:?} {zoomed:?}");
    // The zoom shapes the legends again and leaves the geometry.
    let after = kb.read(cx, |view| view.stats());
    assert_eq!(after.scene_builds, before.scene_builds);
    assert_eq!(after.legend_builds, before.legend_builds + 1);
    for (slot, part) in [(TURNED, Part::Outer), (MASKED, Part::Inner), (ISO, Part::Outer)] {
        let at = kb.at(cx, slot, part);
        kb.click(cx, at);
        assert_eq!(acts(kb.events(cx)), [click(slot, part)]);
    }

    kb.set_props(cx, |props| props.scale = 0.6);
    let scaled = kb.ui.find(cx, "kb").bounds().size;
    assert!(scaled.width < zoomed.width * 0.65, "{scaled:?}");
    let at = kb.at(cx, TURNED_WIDE, Part::Inner);
    kb.click(cx, at);
    assert_eq!(acts(kb.events(cx)), [click(TURNED_WIDE, Part::Inner)]);
}
