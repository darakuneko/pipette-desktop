// SPDX-License-Identifier: GPL-2.0-or-later
//! The layer hover preview and its settings.

use std::sync::Arc;

use gpui_kit::{ElementId, Pixels, Point, TestAppContext, point, px};
use pipette_layout::MatrixPos;
use pipette_session::Slot;
use pipette_ui::keyboard::Slot as DrawnSlot;
use pipette_ui::state::app_state;

use crate::rig::{Rig, start};

const KC_B: u16 = 0x05;

/// Puts MO(1) on the first key and KC_B under the second on layer 1.
fn with_a_layer_key(rig: &Rig, cx: &mut TestAppContext) {
    let momentary = rig.snapshot(cx).keyboard.as_ref().unwrap().table.deserialize("MO(1)");
    write(rig, cx, 0, 0, u16::try_from(momentary).unwrap());
    write(rig, cx, 1, 1, KC_B);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.set_layer(0, cx);
            editor.deselect(cx);
        });
    });
    rig.frame(cx);
}

fn write(rig: &Rig, cx: &mut TestAppContext, layer: u8, col: u8, code: u16) {
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.set_layer(layer, cx);
            editor.open_popover(Slot::Key { row: 0, col }, false, cx);
            editor.popover_raw(i64::from(code), true, cx);
            editor.deselect(cx);
        });
    });
    rig.wait(cx, "the write", |rig, _| rig.plug.key(usize::from(layer), 0, usize::from(col)) == code);
    rig.settled(cx);
}

/// What the second key of the keymap shows.
fn second_key(rig: &Rig, cx: &mut TestAppContext) -> String {
    let (_, board) = rig.keymap(cx);
    cx.update(|cx| board.read(cx).props().legends[&DrawnSlot::Key(MatrixPos::new(0, 1))].outer.to_string())
}

fn away(rig: &Rig, cx: &mut TestAppContext) {
    rig.hover_point(cx, point(px(4.), px(4.)));
}

fn onto(rig: &Rig, cx: &mut TestAppContext, id: impl Into<ElementId>) {
    let bounds = rig.find(cx, id).bounds();
    let at: Point<Pixels> = bounds.center();
    rig.hover_point(cx, at);
}

fn editor_layer(cx: &mut TestAppContext) -> u8 {
    cx.update(|cx| app_state(cx).editor.read(cx).layer())
}

fn part_of(name: &'static str) -> ElementId {
    ElementId::NamedChild(Arc::new(name.into()), "toggle".into())
}

#[gpui_kit::test]
fn a_dwell_on_a_layer_key_previews_its_layer(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    with_a_layer_key(&rig, cx);
    let plain = second_key(&rig, cx);
    let at = rig.key_at(cx, 0, 0);

    rig.hover_point(cx, at);
    assert_eq!(rig.label(cx, "layer-label"), "Layer 0", "not before the dwell");
    rig.wait(cx, "the preview", |rig, cx| rig.label(cx, "layer-label") == "Preview - Layer 1");
    assert_eq!(second_key(&rig, cx), "B");
    assert_eq!(editor_layer(cx), 0);

    away(&rig, cx);
    assert_eq!(rig.label(cx, "layer-label"), "Layer 0");
    assert_eq!(second_key(&rig, cx), plain);

    // A click acts on the layer itself.
    rig.hover_point(cx, at);
    rig.wait(cx, "the preview again", |rig, cx| rig.label(cx, "layer-label") != "Layer 0");
    rig.click_key(cx, 0, 0);
    assert_eq!(rig.label(cx, "layer-label"), "Layer 0");
}

#[gpui_kit::test]
fn the_layer_numbers_are_swept_after_the_first_dwell(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    onto(&rig, cx, ("layer-num", 1usize));
    assert_eq!(rig.label(cx, "layer-label"), "Layer 0");
    rig.wait(cx, "the preview", |rig, cx| rig.label(cx, "layer-label") == "Preview - Layer 1");
    onto(&rig, cx, ("layer-num", 2usize));
    assert_eq!(rig.label(cx, "layer-label"), "Preview - Layer 2", "at once");
    away(&rig, cx);
    assert_eq!(rig.label(cx, "layer-label"), "Layer 0");
    assert_eq!(editor_layer(cx), 0);
}

#[gpui_kit::test]
fn the_settings_turn_it_off_and_switch_to_the_layer(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click(cx, "menu-button");
    rig.click(cx, "overlay-layer-hover-preview-edit");
    assert!(rig.exists(cx, "layer-preview-settings"));

    rig.click(cx, part_of("layer-preview-enabled"));
    rig.wait(cx, "off", |rig, cx| !rig.snapshot(cx).settings.as_ref().unwrap().prefs.layer_hover_preview);
    rig.press(cx, "escape");
    assert!(!rig.exists(cx, "layer-preview-settings"));
    // The menu stays under the dialog.
    assert!(rig.exists(cx, "overlay-panel-content"));
    rig.click(cx, "menu-button");
    onto(&rig, cx, ("layer-num", 1usize));
    for _ in 0..40 {
        rig.frame(cx);
    }
    assert_eq!(rig.label(cx, "layer-label"), "Layer 0");
    away(&rig, cx);

    rig.click(cx, "menu-button");
    rig.click(cx, "overlay-layer-hover-preview-edit");
    rig.click(cx, part_of("layer-preview-enabled"));
    rig.wait(cx, "on", |rig, cx| rig.snapshot(cx).settings.as_ref().unwrap().prefs.layer_hover_preview);
    rig.click(cx, part_of("layer-preview-auto-switch"));
    rig.wait(cx, "auto switch", |rig, cx| {
        rig.snapshot(cx).settings.as_ref().unwrap().prefs.layer_hover_auto_switch
    });
    rig.click(cx, "layer-preview-settings-close");
    rig.click(cx, "menu-button");

    onto(&rig, cx, ("layer-num", 1usize));
    rig.wait(cx, "the switch", |_, cx| editor_layer(cx) == 1);
    assert_eq!(rig.label(cx, "layer-label"), "Layer 1");
}
