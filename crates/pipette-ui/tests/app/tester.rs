// SPDX-License-Identifier: GPL-2.0-or-later
//! The Key Tester: the keys pressed on the keyboard shown on the keymap.

use std::sync::Arc;

use gpui_kit::{ElementId, TestAppContext};
use pipette_layout::MatrixPos;
use pipette_ui::keyboard::Slot;

use crate::rig::{Rig, start};

fn name(id: &str) -> ElementId {
    ElementId::Name(id.to_owned().into())
}

fn key(row: u32, col: u32) -> Slot {
    Slot::Key(MatrixPos::new(row, col))
}

fn toggle(rig: &Rig, cx: &mut TestAppContext) {
    rig.open_settings(cx);
    rig.click(cx, ElementId::NamedChild(Arc::new(name("overlay-matrix-row")), "toggle".into()));
}

/// Whether the key is drawn as down, and as pressed before.
fn marks(rig: &Rig, cx: &mut TestAppContext, slot: Slot) -> (bool, bool) {
    let (_, board) = rig.keymap(cx);
    cx.update(|cx| {
        let marks = &board.read(cx).props().marks;
        (marks.pressed.contains(&slot), marks.ever_pressed.contains(&slot))
    })
}

fn tester(rig: &Rig, cx: &mut TestAppContext) -> bool {
    rig.snapshot(cx).matrix.tester
}

#[gpui_kit::test]
fn the_tester_asks_for_the_unlock_and_shows_the_keys_pressed(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    toggle(&rig, cx);
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    assert!(!tester(&rig, cx));
    rig.unlock(cx);
    rig.wait(cx, "the tester", tester);

    rig.plug.press(1, 2);
    rig.wait(cx, "the key down", |rig, cx| marks(rig, cx, key(1, 2)) == (true, true));
    rig.plug.release(1, 2);
    rig.wait(cx, "the key up", |rig, cx| marks(rig, cx, key(1, 2)) == (false, true));

    toggle(&rig, cx);
    rig.wait(cx, "off", |rig, cx| !tester(rig, cx) && marks(rig, cx, key(1, 2)) == (false, false));
}

#[gpui_kit::test]
fn locking_and_the_view_matrix_end_the_tester(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    toggle(&rig, cx);
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the tester", tester);

    rig.open_settings(cx);
    rig.click(cx, "overlay-view-matrix-edit");
    rig.wait(cx, "off", |rig, cx| !tester(rig, cx));
    assert!(rig.exists(cx, "view-matrix-modal"));
    rig.press(cx, "escape");

    toggle(&rig, cx);
    rig.wait(cx, "the tester again", tester);
    rig.click(cx, "lock-button");
    rig.wait(cx, "off", |rig, cx| !tester(rig, cx));
}
