// SPDX-License-Identifier: GPL-2.0-or-later
//! The dialogs opened from the picker, and the Keyboard tab's saved side.

use gpui_kit::{ElementId, TestAppContext};
use pipette_ui::state::app_state;

use crate::rig::{Rig, start};

fn name(id: &str) -> ElementId {
    ElementId::Name(id.to_owned().into())
}

fn open_tab(rig: &Rig, cx: &mut TestAppContext, tab: &str) {
    rig.click(cx, name(&format!("picker-tab-{tab}")));
}

#[gpui_kit::test]
fn a_tap_dance_tile_opens_its_entry_and_the_json_writes(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open_tab(&rig, cx, "tapDance");
    rig.click(cx, "td-tile-0");
    rig.wait(cx, "the dialog", |rig, cx| rig.exists(cx, "td-modal"));
    rig.click(cx, "td-modal-close");
    assert!(!rig.exists(cx, "td-modal"));

    // The JSON editor writes what was changed in its text.
    rig.click(cx, "tap-dance-json-editor-btn");
    rig.wait(cx, "the JSON editor", |rig, cx| rig.exists(cx, "json-editor"));
    let count = rig.snapshot(cx).keyboard.as_ref().unwrap().dynamic_counts.tap_dance;
    let mut entries = vec![r#"["KC_B","KC_NO","KC_NO","KC_NO",150]"#.to_owned()];
    entries.resize(usize::from(count), r#"["KC_NO","KC_NO","KC_NO","KC_NO",200]"#.to_owned());
    rig.click(cx, "json-editor-textarea");
    rig.press(cx, "secondary-a");
    rig.type_text(cx, &format!("[{}]", entries.join(",")));
    rig.click(cx, "json-editor-apply");
    rig.wait(cx, "the write", |rig, cx| {
        let keyboard = rig.snapshot(cx).keyboard.clone().unwrap();
        keyboard.tap_dance(0).is_some_and(|e| e.on_tap == 0x05 && e.tapping_term == 150)
    });
    rig.wait(cx, "closed", |rig, cx| !rig.exists(cx, "json-editor"));
}

#[gpui_kit::test]
fn a_macro_tile_asks_for_the_unlock_first(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open_tab(&rig, cx, "macro");
    rig.click(cx, "macro-tile-0");
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    assert!(!rig.exists(cx, "macro-modal-close"));
    rig.unlock(cx);
    rig.wait(cx, "the dialog gone", |rig, cx| !rig.exists(cx, "unlock-dialog"));
    rig.click(cx, "macro-tile-0");
    rig.wait(cx, "the macro editor", |rig, cx| rig.exists(cx, "macro-modal-close"));
    rig.click(cx, "macro-modal-close");
    assert!(!rig.exists(cx, "macro-modal-close"));
}

#[gpui_kit::test]
fn the_keyboard_tab_lists_saved_layouts_and_reports_a_bad_file(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.save("kept", None, cx));
    });
    rig.wait(cx, "the saved layout", |_, cx| {
        cx.update(|cx| app_state(cx).layouts.read(cx).entries().len() == 1)
    });
    let id = cx.update(|cx| app_state(cx).layouts.read(cx).entries()[0].id.clone());

    open_tab(&rig, cx, "keyboard");
    rig.click(cx, "picker-source-file");
    let stored = name(&format!("picker-stored-{uid}"));
    rig.wait(cx, "the stored keyboard", |rig, cx| rig.exists(cx, stored.clone()));
    rig.click(cx, stored.clone());
    let entry = name(&format!("picker-entry-{id}"));
    rig.wait(cx, "its layout", |rig, cx| rig.exists(cx, entry.clone()));
    rig.click(cx, entry);
    rig.wait(cx, "no list", |rig, cx| !rig.exists(cx, "picker-browse-list"));
    assert!(!rig.exists(cx, "picker-load-error"));

    rig.click(cx, "picker-source-device");
    rig.click(cx, "picker-source-file");
    let bad = rig.user_data().join("bad.pipette");
    std::fs::write(&bad, "[]").unwrap();
    rig.wait(cx, "the load button", |rig, cx| rig.exists(cx, "picker-load-file"));
    rig.click(cx, "picker-load-file");
    rig.choose_file(cx, bad);
    rig.wait(cx, "the error", |rig, cx| rig.exists(cx, "picker-load-error"));
}

#[gpui_kit::test]
fn a_tap_dance_key_shows_its_entry_under_the_pointer(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let code = rig.snapshot(cx).keyboard.as_ref().unwrap().table.deserialize("TD(0)");
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.open_popover(pipette_session::Slot::Key { row: 0, col: 0 }, false, cx);
            editor.popover_raw(code, true, cx);
            editor.deselect(cx);
        });
    });
    rig.wait(cx, "the write", |rig, _| i64::from(rig.plug.key(0, 0, 0)) == code);
    rig.settled(cx);
    // The entry has something to show.
    cx.update(|cx| {
        let session = app_state(cx).session.read(cx);
        let entry = pipette_session::DynamicEntry::TapDance(pipette_vial::TapDanceEntry {
            on_tap: 0x05,
            ..Default::default()
        });
        drop(session.commands().set_entry(0, entry));
    });
    rig.wait(cx, "the entry", |rig, cx| {
        rig.snapshot(cx).keyboard.as_ref().unwrap().tap_dance(0).is_some_and(|e| e.on_tap == 0x05)
    });
    let at = rig.key_at(cx, 0, 0);
    rig.hover_point(cx, at);
    rig.wait(cx, "the bubble", |rig, cx| rig.exists(cx, "keymap-entry-bubble"));
}
