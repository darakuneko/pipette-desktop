// SPDX-License-Identifier: GPL-2.0-or-later
//! The lighting dialog, on the virtual keyboard's VialRGB and on a keyboard
//! with a QMK backlight and underglow.

use std::time::Duration;

use gpui_kit::{
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, TestAppContext,
    point,
};

use gpui_kit::test::TestWindowExt as _;

use crate::rig::{Rig, start};

const RGBLIGHT_COLOR: u8 = 0x83;

fn open(rig: &Rig, cx: &mut TestAppContext) {
    rig.connect(cx);
    rig.click(cx, "picker-tab-lighting");
    rig.click(cx, "lighting-settings-btn");
    rig.wait(cx, "the dialog", |rig, cx| rig.exists(cx, "editor-lighting"));
}

/// The place `share` of the way along the middle of `id`.
fn along(rig: &Rig, cx: &mut TestAppContext, id: &'static str, share: f32) -> Point<Pixels> {
    let bounds = rig.find(cx, id).bounds();
    point(bounds.left() + bounds.size.width * share, bounds.center().y)
}

fn mouse(rig: &Rig, cx: &mut TestAppContext, event: impl gpui_kit::InputEvent) {
    rig.with(cx, |window, cx| {
        window.dispatch_event(event.to_platform_input(), cx);
        window.render_frame(cx);
    });
}

fn press(rig: &Rig, cx: &mut TestAppContext, position: Point<Pixels>) {
    mouse(
        rig,
        cx,
        MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        },
    );
}

fn drag_to(rig: &Rig, cx: &mut TestAppContext, position: Point<Pixels>) {
    // The first move of a press only starts the drag, as a pointer that
    // moves on does.
    for _ in 0..2 {
        let moved = MouseMoveEvent {
            position,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        };
        mouse(rig, cx, moved);
    }
}

fn release(rig: &Rig, cx: &mut TestAppContext, position: Point<Pixels>) {
    let up =
        MouseUpEvent { button: MouseButton::Left, position, modifiers: Modifiers::default(), click_count: 1 };
    mouse(rig, cx, up);
    rig.frame(cx);
}

fn disabled(rig: &Rig, cx: &mut TestAppContext, id: &'static str) -> bool {
    rig.find(cx, id).disabled() == Some(true)
}

/// The lighting commands the keyboard got since the last call.
fn sent(rig: &Rig) -> Vec<[u8; 8]> {
    let taken = rig.plug.taken();
    let lighting = taken.iter().filter(|r| matches!(r[0], 0x07 | 0x09));
    lighting.map(|r| std::array::from_fn(|i| r[i])).collect()
}

#[gpui_kit::test]
fn a_slider_drag_writes_few_values_and_always_the_last(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    open(&rig, cx);
    assert!(disabled(&rig, cx, "lighting-save"));
    sent(&rig);

    let from = along(&rig, cx, "vialrgb-speed", 0.1);
    let places: Vec<_> =
        (1..=20).map(|step| along(&rig, cx, "vialrgb-speed", 0.1 + 0.04 * step as f32)).collect();
    let end = along(&rig, cx, "vialrgb-speed", 1.2);
    // The keyboard answers nothing while the pointer moves.
    rig.plug.hold_writes(true);
    press(&rig, cx, from);
    for at in places {
        drag_to(&rig, cx, at);
    }
    drag_to(&rig, cx, end);
    release(&rig, cx, end);
    rig.plug.hold_writes(false);
    rig.wait(cx, "the last value", |rig, _| rig.plug.vialrgb().1 == 255);
    let writes = sent(&rig);
    // The one that was on its way, and the last value.
    assert_eq!(writes.len(), 2, "{writes:?}");
    assert!(writes.iter().all(|w| w[0] == 0x07), "nothing is stored by a drag");

    // Save stores what the keyboard shows, after it.
    rig.click(cx, "lighting-save");
    rig.wait(cx, "saved", |rig, cx| disabled(rig, cx, "lighting-save"));
    assert_eq!(sent(&rig), [[0x09, 0, 0, 0, 0, 0, 0, 0]]);
}

#[gpui_kit::test]
fn a_colour_is_picked_typed_and_reverted(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    open(&rig, cx);
    let opened = rig.plug.vialrgb();

    rig.click(cx, ("palette-cell", 40usize));
    rig.wait(cx, "red", |rig, _| {
        let (_, _, hue, sat, val) = rig.plug.vialrgb();
        (hue, sat, val) == (0, 255, 255)
    });

    rig.click(cx, "hex-input");
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "0000ff");
    rig.press(cx, "enter");
    rig.wait(cx, "blue", |rig, _| rig.plug.vialrgb().2 == 170);
    assert_eq!(rig.find(cx, "hex-input").value(), Some("0000FF"));

    // What is not a colour is dropped.
    rig.click(cx, "hex-input");
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "nope");
    rig.press(cx, "enter");
    assert_eq!(rig.find(cx, "hex-input").value(), Some("0000FF"));

    rig.click(cx, "picker-mode-hsv");
    let at = along(&rig, cx, "hue-bar", 1. / 3.);
    press(&rig, cx, at);
    release(&rig, cx, at);
    rig.wait(cx, "green", |rig, _| rig.plug.vialrgb().2 == 85);
    let corner = rig.find(cx, "sv-picker").bounds().bottom_right();
    let left = along(&rig, cx, "sv-picker", 0.);
    press(&rig, cx, left);
    drag_to(&rig, cx, corner);
    release(&rig, cx, corner);
    rig.wait(cx, "black", |rig, _| {
        let (_, _, _, sat, val) = rig.plug.vialrgb();
        (sat, val) == (255, 0)
    });

    rig.click(cx, "lighting-revert");
    rig.click(cx, "lighting-revert");
    rig.wait(cx, "as opened", |rig, _| rig.plug.vialrgb() == opened);
    rig.wait(cx, "nothing to save", |rig, cx| !rig.exists(cx, "lighting-revert"));
    rig.click(cx, "lighting-modal-close");
    assert!(!rig.exists(cx, "editor-lighting"));
}

#[gpui_kit::test]
fn a_backlight_and_underglow_are_written_by_value(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.plug.with_qmk_lighting();
    open(&rig, cx);
    assert!(!rig.exists(cx, "vialrgb-effect"));
    // All Off takes no colour.
    assert!(!rig.exists(cx, "color-preview"));

    rig.click(cx, "backlight-breathing");
    rig.wait(cx, "breathing", |rig, _| rig.plug.lighting(0x0a)[0] == 1);
    let at = along(&rig, cx, "backlight-brightness", 0.5);
    let past = along(&rig, cx, "backlight-brightness", 1.2);
    press(&rig, cx, at);
    drag_to(&rig, cx, past);
    release(&rig, cx, past);
    rig.wait(cx, "full", |rig, _| rig.plug.lighting(0x09)[0] == 255);

    rig.click(cx, "rgblight-effect");
    rig.press(cx, "down");
    rig.press(cx, "enter");
    rig.wait(cx, "the effect", |rig, _| rig.plug.lighting(0x81)[0] == 1);
    rig.wait(cx, "its colour", |rig, cx| rig.exists(cx, "color-preview"));

    rig.click(cx, ("palette-cell", 43usize));
    rig.wait(cx, "the colour", |rig, _| {
        rig.plug.lighting(RGBLIGHT_COLOR) == [77, 255] && rig.plug.lighting(0x80)[0] == 255
    });
    rig.click(cx, "lighting-save");
    rig.wait(cx, "saved", |rig, cx| disabled(rig, cx, "lighting-save"));
    assert_eq!(sent(&rig).last().map(|r| r[0]), Some(0x09));
}

#[gpui_kit::test]
fn the_keyboard_going_during_a_drag_closes_the_dialog(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    open(&rig, cx);
    rig.plug.set_write_delay(Duration::from_millis(30));
    let from = along(&rig, cx, "vialrgb-brightness", 0.2);
    press(&rig, cx, from);
    let on = along(&rig, cx, "vialrgb-brightness", 0.4);
    let further = along(&rig, cx, "vialrgb-brightness", 0.6);
    drag_to(&rig, cx, on);
    rig.plug.unplug();
    drag_to(&rig, cx, further);
    rig.wait(cx, "no dialog", |rig, cx| !rig.exists(cx, "editor-lighting"));
    // The pointer is still down where the slider was.
    drag_to(&rig, cx, from);
    release(&rig, cx, from);
    rig.wait(cx, "the device list", |rig, cx| rig.snapshot(cx).keyboard.is_none());
}
