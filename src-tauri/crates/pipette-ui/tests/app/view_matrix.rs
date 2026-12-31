// SPDX-License-Identifier: GPL-2.0-or-later
//! The View Matrix editor.

use gpui_kit::{Modifiers, TestAppContext};
use pipette_js_json::stringify;
use pipette_layout::MatrixPos;
use pipette_ui::keyboard::{Part, Slot};
use pipette_ui::state::app_state;

use crate::rig::{Rig, start};

fn open(rig: &Rig, cx: &mut TestAppContext) {
    rig.open_settings(cx);
    rig.click(cx, "overlay-view-matrix-edit");
    assert!(rig.exists(cx, "view-matrix-modal"));
    assert!(!rig.exists(cx, "overlay-panel-content"));
}

fn click_in_dialog(rig: &Rig, cx: &mut TestAppContext, row: u32, col: u32) {
    let (pane, _) = rig.keymap(cx);
    let at = cx.update(|cx| {
        let board = pane.read(cx).view_matrix_board(cx).expect("the dialog is open");
        board.read(cx).part_position(Slot::Key(MatrixPos::new(row, col)), Part::Outer).expect("drawn")
    });
    rig.click_point(cx, at, Modifiers::default());
}

fn legend(rig: &Rig, cx: &mut TestAppContext, row: u32, col: u32) -> String {
    let (pane, _) = rig.keymap(cx);
    cx.update(|cx| {
        let board = pane.read(cx).view_matrix_board(cx).expect("the dialog is open");
        board.read(cx).props().legends[&Slot::Key(MatrixPos::new(row, col))].outer.to_string()
    })
}

fn saved(rig: &Rig, cx: &mut TestAppContext) -> Option<String> {
    rig.snapshot(cx).settings.as_ref().unwrap().prefs.view_matrix.as_ref().map(stringify)
}

/// Chooses the option `steps` below (or above) the one a list opens on.
fn choose(rig: &Rig, cx: &mut TestAppContext, list: &'static str, key: &str, steps: usize) {
    rig.click(cx, list);
    for _ in 0..steps {
        rig.press(cx, key);
    }
    rig.press(cx, "enter");
}

#[gpui_kit::test]
fn places_are_edited_drawn_and_reset(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx);
    assert_eq!(legend(&rig, cx, 0, 1), "R 0\nC 1");

    click_in_dialog(&rig, cx, 0, 1);
    choose(&rig, cx, "view-matrix-row-select", "down", 1);
    rig.wait(cx, "the new row", |rig, cx| saved(rig, cx).as_deref() == Some(r#"{"0,1":{"row":1,"col":1}}"#));
    rig.wait(cx, "the legend", |rig, cx| legend(rig, cx, 0, 1) == "R 1\nC 1");

    // Back on its own row the last entry goes.
    choose(&rig, cx, "view-matrix-row-select", "up", 1);
    rig.wait(cx, "an empty map", |rig, cx| saved(rig, cx).as_deref() == Some("{}"));

    choose(&rig, cx, "view-matrix-col-select", "down", 1);
    rig.wait(cx, "a new column", |rig, cx| saved(rig, cx).as_deref() == Some(r#"{"0,1":{"row":0,"col":2}}"#));

    rig.click(cx, "view-matrix-wires-toggle");
    rig.wait(cx, "the wires", |rig, cx| rig.snapshot(cx).settings.as_ref().unwrap().prefs.view_matrix_wires);
    let (_, keymap) = rig.keymap(cx);
    rig.wait(cx, "the wires on the keymap", |_, cx| cx.update(|cx| keymap.read(cx).props().wires.is_some()));

    rig.click(cx, "view-matrix-reset-button");
    assert_eq!(saved(&rig, cx).as_deref(), Some(r#"{"0,1":{"row":0,"col":2}}"#), "asked first");
    rig.click(cx, "view-matrix-reset-confirm-button");
    // The field is removed, as the app's reset removes it.
    rig.wait(cx, "the reset", |rig, cx| saved(rig, cx).is_none());

    rig.press(cx, "escape");
    assert!(!rig.exists(cx, "view-matrix-modal"));
}

#[gpui_kit::test]
fn the_unlock_dialog_closes_it(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.request_unlock(cx));
    });
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    assert!(!rig.exists(cx, "view-matrix-modal"));
}
