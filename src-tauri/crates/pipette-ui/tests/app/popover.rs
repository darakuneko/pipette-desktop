// SPDX-License-Identifier: GPL-2.0-or-later
//! The key popover over the keymap.

use std::time::Duration;

use gpui_kit::{Modifiers, TestAppContext, point, px};
use pipette_session::Slot;
use pipette_ui::keyboard::Part;
use pipette_ui::state::app_state;

use crate::rig::{Rig, start};

const KC_B: u16 = 0x05;
const KC_C: u16 = 0x06;
const KC_ESC: u16 = 0x29;
const KC_1: u16 = 0x1e;
const LSFT_A: u16 = 0x0204;

const QUICK: &str = r#"{"defaultQuickSelect":true}"#;
const STAY: &str = r#"{"defaultQuickSelect":true,"defaultAutoAdvance":false}"#;

/// The key the popover is open on, and whether on its inner part.
fn target(cx: &mut TestAppContext) -> Option<(Slot, bool)> {
    cx.update(|cx| app_state(cx).editor.read(cx).popover().map(|p| (p.slot, p.mask_clicked)))
}

fn open(rig: &Rig, cx: &mut TestAppContext, row: u32, col: u32, part: Part) {
    rig.double_click_key(cx, row, col, part);
    rig.wait(cx, "the popover", |rig, cx| rig.exists(cx, "popover-tab-key"));
}

fn gone(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "no popover", |rig, cx| !rig.exists(cx, "popover-tab-key"));
}

/// Replaces the text of the box that has the focus.
fn retype(rig: &Rig, cx: &mut TestAppContext, text: &str) {
    rig.press(cx, "secondary-a");
    rig.type_text(cx, text);
}

/// Picks a keycode from the search's results.
fn pick(rig: &Rig, cx: &mut TestAppContext, query: &str, qmk_id: &str) {
    retype(rig, cx, query);
    let id = gpui_kit::ElementId::Name(format!("popover-result-{qmk_id}").into());
    rig.click(cx, id);
}

fn apply_code(rig: &Rig, cx: &mut TestAppContext, hex: &str) {
    rig.click(cx, "popover-tab-code");
    rig.click(cx, "popover-hex-input");
    retype(rig, cx, hex);
    rig.click(cx, "popover-code-apply");
}

fn written(rig: &Rig, cx: &mut TestAppContext, row: usize, col: usize, code: u16) {
    rig.wait(cx, "the write", |rig, _| rig.plug.key(0, row, col) == code);
    rig.settled(cx);
}

#[gpui_kit::test]
fn a_pick_waits_for_enter_and_the_walk_moves_on(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, 0, 0, Part::Outer);
    assert_eq!(target(cx), Some((Slot::Key { row: 0, col: 0 }, false)));

    pick(&rig, cx, "b", "KC_B");
    rig.frame(cx);
    assert_eq!(rig.plug.key(0, 0, 0), KC_ESC, "quick select is off by default");
    rig.press(cx, "enter");
    written(&rig, cx, 0, 0, KC_B);
    rig.wait(cx, "the next key", |_, cx| target(cx) == Some((Slot::Key { row: 0, col: 1 }, false)));
    let selected = cx.update(|cx| app_state(cx).editor.read(cx).selected());
    assert_eq!(selected.map(|s| s.slot), Some(Slot::Key { row: 0, col: 1 }));
    assert!(rig.exists(cx, "popover-tab-key"));
    // The top step changed the key before this one.
    assert!(!rig.exists(cx, "popover-undo"));
}

#[gpui_kit::test]
fn undo_and_redo_from_the_popover_close_it(cx: &mut TestAppContext) {
    let rig = start(cx, STAY);
    rig.connect(cx);
    open(&rig, cx, 0, 1, Part::Outer);
    pick(&rig, cx, "c", "KC_C");
    written(&rig, cx, 0, 1, KC_C);
    // Without the walk a choice closes the popover.
    gone(&rig, cx);

    rig.wait(cx, "the undo step", |rig, cx| rig.snapshot(cx).history.undo.is_some());
    open(&rig, cx, 0, 1, Part::Outer);
    assert!(!rig.exists(cx, "popover-redo"));
    rig.click(cx, "popover-undo");
    written(&rig, cx, 0, 1, KC_1);
    gone(&rig, cx);

    rig.wait(cx, "the redo step", |rig, cx| rig.snapshot(cx).history.redo.is_some());
    open(&rig, cx, 0, 1, Part::Outer);
    rig.click(cx, "popover-redo");
    written(&rig, cx, 0, 1, KC_C);
    gone(&rig, cx);
}

#[gpui_kit::test]
fn the_code_tab_writes_a_number_and_the_inner_part_keeps_the_wrapper(cx: &mut TestAppContext) {
    let rig = start(cx, STAY);
    rig.connect(cx);
    open(&rig, cx, 0, 0, Part::Outer);
    apply_code(&rig, cx, "0204");
    written(&rig, cx, 0, 0, LSFT_A);
    gone(&rig, cx);

    open(&rig, cx, 0, 0, Part::Inner);
    assert_eq!(target(cx), Some((Slot::Key { row: 0, col: 0 }, true)));
    pick(&rig, cx, "b", "KC_B");
    written(&rig, cx, 0, 0, 0x0205);
    gone(&rig, cx);

    // From the outer part the popover keeps the wrapper it shows.
    open(&rig, cx, 0, 0, Part::Outer);
    pick(&rig, cx, "c", "KC_C");
    written(&rig, cx, 0, 0, 0x0200 | KC_C);
}

#[gpui_kit::test]
fn a_wrapper_pick_stays_open_and_modifiers_rewrite_it(cx: &mut TestAppContext) {
    let rig = start(cx, QUICK);
    rig.connect(cx);
    open(&rig, cx, 0, 0, Part::Outer);
    pick(&rig, cx, "lsft", "LSFT(kc)");
    rig.wait(cx, "the wrapper", |rig, _| rig.plug.key(0, 0, 0) == 0x0200);
    rig.settled(cx);
    assert_eq!(target(cx), Some((Slot::Key { row: 0, col: 0 }, false)));
    assert!(rig.exists(cx, "popover-tab-key"));

    open(&rig, cx, 0, 1, Part::Outer);
    rig.click(cx, "popover-mode-mod-mask");
    rig.click(cx, "mod-LCtl");
    written(&rig, cx, 0, 1, 0x0100 | KC_1);
    assert_eq!(target(cx), Some((Slot::Key { row: 0, col: 1 }, false)), "modifiers keep it open");
}

#[gpui_kit::test]
fn the_sidebar_changes_the_layer_under_the_popover(cx: &mut TestAppContext) {
    let rig = start(cx, QUICK);
    rig.connect(cx);
    open(&rig, cx, 0, 0, Part::Outer);
    rig.click(cx, "popover-layer-1");
    assert_eq!(cx.update(|cx| app_state(cx).editor.read(cx).layer()), 1);
    assert_eq!(target(cx), Some((Slot::Key { row: 0, col: 0 }, false)));
    pick(&rig, cx, "b", "KC_B");
    rig.wait(cx, "the write on layer 1", |rig, _| rig.plug.key(1, 0, 0) == KC_B);
    assert_eq!(rig.plug.key(0, 0, 0), KC_ESC);
}

#[gpui_kit::test]
fn escape_the_close_button_and_a_press_outside_close_it(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, 0, 0, Part::Outer);
    rig.press(cx, "escape");
    gone(&rig, cx);
    // Escape also drops the selection.
    assert!(cx.update(|cx| app_state(cx).editor.read(cx).selected()).is_none());

    open(&rig, cx, 0, 0, Part::Outer);
    rig.click(cx, "popover-close");
    gone(&rig, cx);
    assert!(cx.update(|cx| app_state(cx).editor.read(cx).selected()).is_some());

    open(&rig, cx, 0, 0, Part::Outer);
    rig.click_point(cx, point(px(4.), px(4.)), Modifiers::default());
    gone(&rig, cx);
    assert_eq!(rig.plug.key(0, 0, 0), KC_ESC);
    assert_eq!(target(cx), None);
}

#[gpui_kit::test]
fn a_boot_keycode_waits_for_the_unlock(cx: &mut TestAppContext) {
    let rig = start(cx, STAY);
    rig.connect(cx);
    let boot = rig.snapshot(cx).keyboard.as_ref().unwrap().table.deserialize("QK_BOOT");
    assert!(!rig.plug.unlocked());
    open(&rig, cx, 0, 0, Part::Outer);
    apply_code(&rig, cx, &format!("{boot:04x}"));
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    // The popover is not drawn over the dialog, and nothing is written yet.
    assert!(!rig.exists(cx, "popover-tab-key"));
    assert_eq!(rig.plug.key(0, 0, 0), KC_ESC);

    rig.unlock(cx);
    written(&rig, cx, 0, 0, u16::try_from(boot).unwrap());
    gone(&rig, cx);
}

/// The pointer stays where the device's button was; no key was ever drawn
/// there for it to have entered.
#[gpui_kit::test]
fn connecting_leaves_no_bubble_behind(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.resize(cx, 1440., 1024.);
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    rig.click(cx, ("device-button", 0usize));
    rig.wait(cx, "the keymap", |rig, cx| rig.exists(cx, "primary-pane"));
    for _ in 0..3 {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
    assert!(!rig.exists(cx, "keycode-bubble"));
}
