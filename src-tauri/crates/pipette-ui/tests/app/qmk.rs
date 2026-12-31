// SPDX-License-Identifier: GPL-2.0-or-later
//! The QMK settings dialogs opened from under the picker's tabs.

use gpui_kit::{ElementId, TestAppContext};

use crate::rig::{Rig, start};
use crate::wire::{QMK_GET, QMK_SET};

fn name(id: &str) -> ElementId {
    ElementId::Name(id.to_owned().into())
}

/// Connects and opens the settings dialog behind `button` on the picker tab
/// `tab`.
fn open(rig: &Rig, cx: &mut TestAppContext, tab: &str, button: &'static str) {
    rig.click(cx, name(&format!("picker-tab-{tab}")));
    rig.click(cx, button);
    rig.wait(cx, "the values", |rig, cx| rig.exists(cx, "editor-qmk-settings"));
}

fn checked(rig: &Rig, cx: &mut TestAppContext, id: &str) -> Option<bool> {
    rig.find(cx, name(id)).checked()
}

fn disabled(rig: &Rig, cx: &mut TestAppContext, id: &'static str) -> bool {
    rig.find(cx, id).disabled() == Some(true)
}

fn retype(rig: &Rig, cx: &mut TestAppContext, id: &str, text: &str) {
    rig.click(cx, name(id));
    rig.press(cx, "secondary-a");
    rig.type_text(cx, text);
}

/// The QMK setting writes since the last call, as QSIDs.
fn written(rig: &Rig) -> Vec<u16> {
    let taken = rig.plug.taken();
    let sets = taken.iter().filter(|r| r[0] == 0xfe && r[1] == QMK_SET);
    sets.map(|r| u16::from_le_bytes([r[2], r[3]])).collect()
}

fn saved(rig: &Rig, cx: &mut TestAppContext) {
    rig.click(cx, "qmk-save");
    rig.wait(cx, "saved", |rig, cx| {
        rig.exists(cx, "qmk-save-status") && rig.label(cx, "qmk-save-status") == "Saved"
    });
}

#[gpui_kit::test]
fn a_bit_of_a_four_byte_setting_is_saved_and_reset(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, "behavior", "magic-settings-btn");
    assert_eq!(checked(&rig, cx, "qmk-field-21-1"), Some(false));
    assert!(disabled(&rig, cx, "qmk-save"));
    written(&rig);

    rig.click(cx, name("qmk-field-21-1"));
    rig.click(cx, name("qmk-field-21-9"));
    saved(&rig, cx);
    assert_eq!(rig.plug.setting(21, 4), [0b10, 0b10, 0, 0]);
    assert_eq!(written(&rig), [21]);
    assert!(disabled(&rig, cx, "qmk-save"));

    // Reset takes a second click.
    rig.click(cx, "qmk-reset");
    assert_eq!(rig.plug.setting(21, 4), [0b10, 0b10, 0, 0]);
    rig.click(cx, "qmk-reset");
    rig.wait(cx, "the defaults", |rig, cx| {
        rig.exists(cx, "editor-qmk-settings") && checked(rig, cx, "qmk-field-21-1") == Some(false)
    });
    assert_eq!(rig.plug.setting(21, 4), [0, 0, 0, 0]);
    rig.click(cx, "qmk-settings-close");
    assert!(!rig.exists(cx, "editor-qmk-settings"));
}

#[gpui_kit::test]
fn numbers_of_one_and_two_bytes_are_saved_and_reverted(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, "tapDance", "tap-hold-settings-btn");
    written(&rig);
    retype(&rig, cx, "qmk-field-7-0", "300");
    retype(&rig, cx, "qmk-field-20-11", "9");
    saved(&rig, cx);
    assert_eq!(rig.plug.setting(7, 2), 300u16.to_le_bytes());
    assert_eq!(rig.plug.setting(20, 1), [9]);
    assert_eq!(written(&rig), [7, 20]);

    retype(&rig, cx, "qmk-field-7-0", "120");
    assert!(!disabled(&rig, cx, "qmk-save"));
    rig.click(cx, "qmk-revert");
    rig.click(cx, "qmk-revert");
    assert!(disabled(&rig, cx, "qmk-save"));
    assert_eq!(rig.find(cx, name("qmk-field-7-0")).value(), Some("300"));
    assert_eq!(written(&rig), Vec::<u16>::new());
}

#[gpui_kit::test]
fn a_setting_that_cannot_be_read_is_unknown_and_never_written(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.plug.refuse_setting(QMK_GET, 7);
    rig.connect(cx);
    open(&rig, cx, "tapDance", "tap-hold-settings-btn");
    assert_eq!(rig.label(cx, name("qmk-field-7-0")), "Could not be read");
    written(&rig);
    rig.click(cx, name("qmk-field-22-5"));
    saved(&rig, cx);
    assert_eq!(written(&rig), [22]);
}

#[gpui_kit::test]
fn a_failed_write_is_reported_and_can_be_tried_again(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, "combo", "combo-settings-btn");
    let before = rig.plug.setting(2, 2);
    rig.plug.refuse_setting(QMK_SET, 2);
    retype(&rig, cx, "qmk-field-2-0", "75");
    rig.click(cx, "qmk-save");
    rig.wait(cx, "the failure", |rig, cx| {
        rig.exists(cx, "qmk-save-status") && rig.label(cx, "qmk-save-status").starts_with("Failed to save")
    });
    assert_eq!(rig.plug.setting(2, 2), before);
    assert!(!disabled(&rig, cx, "qmk-save"));

    rig.plug.accept_settings();
    saved(&rig, cx);
    assert_eq!(rig.plug.setting(2, 2), 75u16.to_le_bytes());
}

#[gpui_kit::test]
fn the_dialog_closes_with_the_keyboard(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, "combo", "combo-settings-btn");
    rig.plug.unplug();
    rig.wait(cx, "no dialog", |rig, cx| !rig.exists(cx, "editor-qmk-settings"));
}

/// The editors' modals have no frame, unlike the panels' ones, so what is in
/// them starts right at the padding.
#[gpui_kit::test]
fn the_settings_modal_has_no_frame(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, "tapDance", "tap-hold-settings-btn");
    rig.wait(cx, "the values", |rig, cx| rig.exists(cx, "editor-qmk-settings"));
    let panel = rig.find(cx, "qmk-settings").bounds();
    let content = rig.find(cx, "editor-qmk-settings").bounds();
    assert_eq!(content.left() - panel.left(), gpui_kit::px(24.));
}

/// The numbers stand at the left of their fields: a click past one puts the
/// caret after it.
#[gpui_kit::test]
fn numbers_stand_at_the_left_of_their_fields(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, "tapDance", "tap-hold-settings-btn");
    rig.wait(cx, "the values", |rig, cx| rig.exists(cx, "editor-qmk-settings"));
    let field = rig.find(cx, name("qmk-field-7-0")).bounds();
    let before = rig.find(cx, name("qmk-field-7-0")).value().unwrap().to_owned();
    let past = gpui_kit::point(field.left() + gpui_kit::px(60.), field.center().y);
    rig.click_point(cx, past, gpui_kit::Modifiers::default());
    rig.type_text(cx, "1");
    assert_eq!(rig.find(cx, name("qmk-field-7-0")).value(), Some(format!("{before}1").as_str()));
}

/// A bit changed meanwhile, as by an MCP client, is not put back by a Save of
/// another bit of the same number.
#[gpui_kit::test]
fn a_save_keeps_the_bits_changed_meanwhile(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, "behavior", "magic-settings-btn");
    let ticket = cx.update(|cx| {
        pipette_ui::state::app_state(cx).session.read(cx).commands().set_qmk_setting(21, vec![0b100, 0, 0, 0])
    });
    rig.wait(cx, "the other write", |rig, _| rig.plug.setting(21, 4) == [0b100, 0, 0, 0]);
    drop(ticket);

    rig.click(cx, name("qmk-field-21-1"));
    saved(&rig, cx);
    assert_eq!(rig.plug.setting(21, 4), [0b110, 0, 0, 0]);
    assert_eq!(checked(&rig, cx, "qmk-field-21-2"), Some(true));
}
