// SPDX-License-Identifier: GPL-2.0-or-later
//! Connecting and editing the keymap.

use gpui_kit::{Modifiers, TestAppContext, point, px};
use pipette_session::Connection;
use pipette_ui::state::{app_state, walk_keys};

use crate::rig::start;

const KC_A: u16 = 0x04;
const KC_ESC: u16 = 0x29;
const KC_1: u16 = 0x1e;

#[gpui_kit::test]
fn connects_from_the_device_list(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    assert_eq!(rig.label(cx, ("device-button", 0usize)), "Virtual Keyboard 7a79:f063");
    assert!(!rig.exists(cx, "status-bar"));

    rig.connect(cx);
    assert!(rig.exists(cx, "status-bar"));
    assert!(!rig.exists(cx, "connecting-overlay"));
    assert_eq!(rig.label(cx, "layer-label"), "Layer 0");
    assert_eq!(rig.plug.key(0, 0, 0), KC_ESC);
    let snapshot = rig.snapshot(cx);
    assert!(matches!(snapshot.connection, Connection::Connected { .. }));
    // At most one update of the entity for every frame.
    let updates = cx.update(|cx| app_state(cx).session.read(cx).updates());
    assert!(updates <= snapshot.revision);

    rig.click(cx, "disconnect-button");
    rig.wait(cx, "the device list again", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
}

#[gpui_kit::test]
fn changes_layers_and_renames_one(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();

    rig.click(cx, ("layer-num", 1usize));
    assert_eq!(cx.update(|cx| app_state(cx).editor.read(cx).layer()), 1);
    assert_eq!(rig.label(cx, "layer-label"), "Layer 1");

    rig.click(cx, ("layer-name", 1usize));
    assert!(rig.exists(cx, ("layer-name-input", 1usize)));
    rig.type_text(cx, "Nav");
    rig.press(cx, "enter");
    rig.wait(cx, "the new name", |rig, cx| rig.label(cx, "layer-label") == "Nav");
    rig.settled(cx);
    rig.wait(cx, "the settings file", |rig, _| {
        std::fs::read_to_string(rig.settings_file(&uid)).is_ok_and(|text| text.contains("\"Nav\""))
    });

    // Escape keeps the name.
    rig.click(cx, ("layer-name", 1usize));
    rig.type_text(cx, "x");
    rig.press(cx, "escape");
    assert_eq!(rig.label(cx, ("layer-name", 1usize)), "Nav");
}

#[gpui_kit::test]
fn swaps_keys_by_dragging_and_undoes(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let (a, b) = (rig.plug.key(0, 0, 0), rig.plug.key(0, 0, 1));
    assert_eq!((a, b), (KC_ESC, KC_1));

    rig.drag_keys(cx, (0, 0), (0, 1));
    rig.wait(cx, "the swap", |rig, _| rig.plug.key(0, 0, 0) == b && rig.plug.key(0, 0, 1) == a);
    rig.settled(cx);
    rig.wait(cx, "the undo step", |rig, cx| rig.snapshot(cx).history.undo.is_some());

    rig.click(cx, "undo-button");
    rig.wait(cx, "the undo", |rig, _| rig.plug.key(0, 0, 0) == a && rig.plug.key(0, 0, 1) == b);
    rig.settled(cx);
    rig.wait(cx, "the redo step", |rig, cx| rig.snapshot(cx).history.redo.is_some());

    // The keyboard shortcuts.
    rig.press(cx, "ctrl-shift-z");
    rig.wait(cx, "the redo", |rig, _| rig.plug.key(0, 0, 0) == b);
    rig.settled(cx);
    rig.press(cx, "ctrl-z");
    rig.wait(cx, "the undo", |rig, _| rig.plug.key(0, 0, 0) == a);
}

#[gpui_kit::test]
fn selects_keys_and_clears_the_selection(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let selected = |cx: &mut TestAppContext| cx.update(|cx| app_state(cx).editor.read(cx).selected());

    rig.click_key(cx, 0, 1);
    assert!(selected(cx).is_some());
    assert!(rig.exists(cx, "selected-keycode"));
    rig.press(cx, "escape");
    assert!(selected(cx).is_none());

    let control = Modifiers { control: true, ..Modifiers::default() };
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    let first = rig.key_at(cx, 1, 1);
    rig.click_point(cx, first, control);
    let last = rig.key_at(cx, 1, 4);
    rig.click_point(cx, last, shift);
    let multi = cx.update(|cx| app_state(cx).editor.read(cx).multi().count());
    assert_eq!(multi, 4);
    rig.press(cx, "escape");
    assert_eq!(cx.update(|cx| app_state(cx).editor.read(cx).multi().count()), 0);
}

#[gpui_kit::test]
fn copies_between_layers_and_pastes(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    // The source shows layer 0; layer 1 of the keymap is edited.
    rig.click(cx, ("layer-num", 1usize));

    // Onto the selected key: a key of the source gives it its keycode.
    rig.click_key(cx, 0, 2);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.assign(KC_A, cx));
    });
    rig.wait(cx, "the assignment", |rig, _| rig.plug.key(1, 0, 2) == KC_A);
    rig.settled(cx);
    // Auto Move selects the next key.
    let next = cx.update(|cx| app_state(cx).editor.read(cx).selected());
    assert!(matches!(next.map(|s| s.slot), Some(pipette_session::Slot::Key { row: 0, col: 3 })));
    rig.press(cx, "escape");

    // With nothing selected, keys of the source are picked and pasted.
    let (keyboard, source) = cx.update(|cx| {
        let keyboard = app_state(cx).session.read(cx).snapshot().keyboard.clone().unwrap();
        let walk = walk_keys(&keyboard, None);
        let order: Vec<u16> =
            walk.iter().map(|k| keyboard.keycode(0, k.row as u8, k.col as u8).unwrap() as u16).collect();
        (keyboard, order)
    });
    assert!(keyboard.layers() > 1);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.picked_click(1, &source, Default::default(), cx);
            let shift = pipette_ui::keyboard::ClickModifiers { shift: true, ctrl: false };
            editor.picked_click(2, &source, shift, cx);
        });
    });
    rig.frame(cx);
    rig.click_key(cx, 2, 1);
    rig.wait(cx, "the paste", |rig, _| {
        rig.plug.key(1, 2, 1) == source[1] && rig.plug.key(1, 2, 2) == source[2]
    });
    rig.settled(cx);
    assert!(!cx.update(|cx| app_state(cx).editor.read(cx).has_picked()));
    rig.press(cx, "ctrl-z");
    rig.wait(cx, "the undo", |rig, _| rig.plug.key(1, 2, 1) != source[1]);
}

#[gpui_kit::test]
fn a_tile_of_the_picker_goes_to_the_selected_key(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click_key(cx, 0, 2);
    rig.click(cx, "pick-KC_A");
    rig.wait(cx, "the assignment", |rig, _| rig.plug.key(0, 0, 2) == KC_A);
    rig.settled(cx);
    // Auto Move selects the next key.
    let next = cx.update(|cx| app_state(cx).editor.read(cx).selected());
    assert!(matches!(next.map(|s| s.slot), Some(pipette_session::Slot::Key { row: 0, col: 3 })));
}

#[gpui_kit::test]
fn the_keyboard_tab_copies_a_key_of_another_layer(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.set_layer(1, cx));
    });
    rig.click(cx, "picker-tab-keyboard");
    rig.click(cx, "picker-device-/dev/hidraw-test");
    // The source has a layer of its own, whatever layer is edited.
    assert_eq!(rig.label(cx, "picker-layer-label"), "Layer 0");
    rig.click(cx, "picker-layer-1");
    assert_eq!(rig.label(cx, "picker-layer-label"), "Layer 1");
    rig.click(cx, "picker-layer-0");

    // Escape of layer 0 goes to the key selected on layer 1.
    rig.click_key(cx, 0, 2);
    let board = rig.find(cx, "picker-board").bounds();
    let first = board.origin + point(px(29.), px(29.));
    rig.click_point(cx, first, Modifiers::default());
    rig.wait(cx, "the copy", |rig, _| rig.plug.key(1, 0, 2) == KC_ESC);
}

#[gpui_kit::test]
fn zooms_the_keymap_and_opens_the_menu(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    let width =
        |rig: &crate::rig::Rig, cx: &mut TestAppContext| rig.find(cx, "primary-pane").bounds().size.width;
    let before = width(&rig, cx);
    rig.click(cx, "zoom-in-button");
    rig.wait(cx, "the scale", |rig, cx| width(rig, cx) > before);
    rig.click(cx, "scale-display");
    rig.press(cx, "ctrl-a");
    rig.type_text(cx, "80");
    rig.press(cx, "enter");
    rig.wait(cx, "the typed scale", |rig, cx| width(rig, cx) < before);
    rig.wait(cx, "the saved scale", |rig, _| {
        std::fs::read_to_string(rig.settings_file(&uid))
            .is_ok_and(|text| text.contains("\"keymapScale\": 0.8") || text.contains("\"keymapScale\":0.8"))
    });

    assert!(!rig.exists(cx, "overlay-panel"));
    rig.click(cx, "menu-button");
    assert!(rig.exists(cx, "overlay-panel"));
    rig.press(cx, "escape");
    assert!(!rig.exists(cx, "overlay-panel"));
}
