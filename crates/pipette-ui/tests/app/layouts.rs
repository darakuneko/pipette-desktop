// SPDX-License-Identifier: GPL-2.0-or-later
//! The Menu's Save tab, import and export.

use std::path::PathBuf;

use gpui_kit::{ElementId, TestAppContext};
use pipette_ui::state::{SavedEntry, app_state};

use crate::rig::{Rig, start};

const KC_A: u16 = 0x04;
const KC_B: u16 = 0x05;
const KC_ESC: u16 = 0x29;

fn entries(cx: &mut TestAppContext) -> Vec<SavedEntry> {
    cx.update(|cx| app_state(cx).layouts.read(cx).entries().to_vec())
}

fn open_save_tab(rig: &Rig, cx: &mut TestAppContext) {
    rig.open_menu(cx);
    rig.click(cx, "overlay-tabs-tab-data");
    rig.wait(cx, "the Save tab", |rig, cx| rig.exists(cx, "overlay-data-panel"));
}

fn save_as_label(rig: &Rig, cx: &mut TestAppContext, label: &str) {
    rig.click(cx, "layout-store-save-input");
    rig.press(cx, "secondary-a");
    rig.type_text(cx, label);
    rig.click(cx, "layout-store-save-submit");
}

/// Holds the unlock keys for the file being applied to a locked keyboard.
fn unlock_for_the_file(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
}

fn part(name: &str, id: &str) -> ElementId {
    ElementId::Name(format!("layout-entry-{name}-{id}").into())
}

/// Writes `code` onto key (0, 0) of layer 0.
fn write_first_key(rig: &Rig, cx: &mut TestAppContext, code: u16) {
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.open_popover(pipette_session::Slot::Key { row: 0, col: 0 }, false, cx);
            editor.popover_raw(i64::from(code), true, cx);
            editor.deselect(cx);
        });
    });
    rig.wait(cx, "the write", |rig, _| rig.plug.key(0, 0, 0) == code);
    rig.settled(cx);
}

#[gpui_kit::test]
fn saves_overwrites_renames_loads_and_deletes(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    write_first_key(&rig, cx, KC_A);
    open_save_tab(&rig, cx);
    assert!(rig.exists(cx, "layout-store-empty"));

    save_as_label(&rig, cx, "one");
    rig.wait(cx, "the entry", |_, cx| entries(cx).len() == 1);
    assert!(rig.exists(cx, "layout-store-saved"));
    let first = entries(cx)[0].clone();
    assert_eq!(first.label, "one");

    // The same label asks before it takes the entry's place.
    save_as_label(&rig, cx, "one");
    assert!(rig.exists(cx, "layout-store-overwrite-confirm"));
    assert_eq!(entries(cx).len(), 1);
    rig.click(cx, "layout-store-overwrite-confirm");
    rig.wait(cx, "the new entry", |_, cx| {
        let now = entries(cx);
        now.len() == 1 && now[0].id != first.id
    });
    let id = entries(cx)[0].id.clone();

    rig.click(cx, part("label", &id));
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "two");
    rig.press(cx, "enter");
    rig.wait(cx, "the new label", |_, cx| entries(cx)[0].label == "two");

    write_first_key(&rig, cx, KC_B);
    open_save_tab(&rig, cx);
    rig.click(cx, part("load", &id));
    assert_eq!(rig.plug.key(0, 0, 0), KC_B, "asked first");
    rig.click(cx, part("load-confirm", &id));
    unlock_for_the_file(&rig, cx);
    rig.wait(cx, "the loaded keymap", |rig, _| rig.plug.key(0, 0, 0) == KC_A);
    rig.settled(cx);
    assert!(rig.exists(cx, "loaded-label"));
    assert_eq!(cx.update(|cx| app_state(cx).layouts.read(cx).loaded_label().to_owned()), "two");

    open_save_tab(&rig, cx);
    rig.click(cx, part("delete", &id));
    assert_eq!(entries(cx).len(), 1, "asked first");
    rig.click(cx, part("delete-confirm", &id));
    rig.wait(cx, "no entry", |_, cx| entries(cx).is_empty());
}

fn out(rig: &Rig, name: &str) -> PathBuf {
    rig.user_data().join(name)
}

#[gpui_kit::test]
fn exports_and_imports_a_file(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    write_first_key(&rig, cx, KC_A);
    open_save_tab(&rig, cx);

    let vil = out(&rig, "board.vil");
    rig.click(cx, "layout-store-current-export-vil");
    rig.save_as(cx, vil.clone());
    rig.wait(cx, "the .vil", |_, _| vil.exists());
    let text = std::fs::read_to_string(&vil).unwrap();
    assert!(text.contains("\"KC_A\""), "{text}");
    assert!(rig.exists(cx, "layout-store-exported"));

    let c = out(&rig, "keymap.c");
    rig.click(cx, "layout-store-current-export-keymap-c");
    rig.save_as(cx, c.clone());
    rig.wait(cx, "the keymap.c", |_, _| c.exists());
    assert!(std::fs::read_to_string(&c).unwrap().contains("keymaps"));

    write_first_key(&rig, cx, KC_ESC);
    rig.open_settings(cx);
    rig.click(cx, "overlay-import-vil");
    rig.choose_file(cx, vil.clone());
    unlock_for_the_file(&rig, cx);
    rig.wait(cx, "the import", |rig, _| rig.plug.key(0, 0, 0) == KC_A);
    rig.settled(cx);
    rig.wait(cx, "done", |_, cx| cx.update(|cx| app_state(cx).layouts.read(cx).imported()));
}

#[gpui_kit::test]
fn a_save_dialog_starts_where_the_last_export_went(cx: &mut TestAppContext) {
    const TO_VIL: &str = "layout-store-current-export-vil";
    const TO_C: &str = "layout-store-current-export-keymap-c";
    let home = std::env::home_dir().unwrap();
    let rig = start(cx, "");
    rig.connect(cx);
    open_save_tab(&rig, cx);
    rig.click(cx, TO_VIL);
    assert_eq!(rig.close_save_dialog(cx), home, "nothing was exported yet");

    let folder = out(&rig, "my exports");
    std::fs::create_dir(&folder).unwrap();
    let vil = folder.join("board.vil");
    rig.click(cx, TO_VIL);
    rig.wait(cx, "the save dialog", |_, cx| cx.did_prompt_for_new_path());
    rig.save_as(cx, vil.clone());
    rig.wait(cx, "the .vil", |_, _| vil.exists());

    // For another kind of file too, and a dialog closed again changes nothing.
    for _ in 0..2 {
        rig.click(cx, TO_C);
        assert_eq!(rig.close_save_dialog(cx), folder);
    }
    let config = std::fs::read_to_string(rig.user_data().join("config.json")).unwrap();
    let config: serde_json::Value = serde_json::from_str(&config).unwrap();
    assert_eq!(config["lastExportFolder"], folder.to_str().unwrap(), "for the next start");

    std::fs::remove_dir_all(&folder).unwrap();
    rig.click(cx, TO_C);
    assert_eq!(rig.close_save_dialog(cx), home, "the folder is gone");
}

#[gpui_kit::test]
fn a_file_of_another_keyboard_asks_first(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    write_first_key(&rig, cx, KC_A);
    open_save_tab(&rig, cx);
    let vil = out(&rig, "other.vil");
    rig.click(cx, "layout-store-current-export-vil");
    rig.save_as(cx, vil.clone());
    rig.wait(cx, "the .vil", |_, _| vil.exists());
    let text = std::fs::read_to_string(&vil).unwrap();
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    let number = u64::from_str_radix(uid.trim_start_matches("0x"), 16).unwrap();
    let other = text.replace(&number.to_string(), &(number + 1).to_string());
    assert_ne!(other, text, "{text}");
    std::fs::write(&vil, other).unwrap();

    write_first_key(&rig, cx, KC_ESC);
    rig.open_settings(cx);
    rig.click(cx, "overlay-import-vil");
    rig.choose_file(cx, vil.clone());
    rig.wait(cx, "the question", |rig, cx| rig.exists(cx, "file-question"));
    rig.click(cx, "file-question-cancel");
    rig.settled(cx);
    assert_eq!(rig.plug.key(0, 0, 0), KC_ESC);

    rig.open_settings(cx);
    rig.click(cx, "overlay-import-vil");
    rig.choose_file(cx, vil.clone());
    rig.wait(cx, "the question", |rig, cx| rig.exists(cx, "file-question"));
    rig.click(cx, "file-question-confirm");
    unlock_for_the_file(&rig, cx);
    rig.wait(cx, "the import", |rig, _| rig.plug.key(0, 0, 0) == KC_A);
}

#[gpui_kit::test]
fn a_file_that_cannot_be_read_or_sideloaded_is_reported(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let bad = out(&rig, "bad.vil");
    std::fs::write(&bad, "{}").unwrap();
    rig.open_settings(cx);
    rig.click(cx, "overlay-import-vil");
    rig.choose_file(cx, bad.clone());
    rig.wait(cx, "the error", |rig, cx| rig.exists(cx, "file-io-error-banner"));
    rig.click(cx, "overlay-sideload-json");
    rig.choose_file(cx, bad);
    rig.wait(cx, "the sideload error", |rig, cx| rig.exists(cx, "sideload-error-banner"));
}

/// The bytes of the file a save dialog is answered with.
fn saved_pdf(rig: &Rig, cx: &mut TestAppContext, path: PathBuf) -> Vec<u8> {
    rig.wait(cx, "the save dialog", |_, cx| cx.did_prompt_for_new_path());
    rig.save_as(cx, path.clone());
    rig.wait(cx, "the PDF", |_, _| path.exists());
    let written = std::fs::read(path).unwrap();
    assert!(written.starts_with(b"%PDF-") && written.ends_with(b"%%EOF"));
    written
}

fn holds(file: &[u8], text: &str) -> bool {
    file.windows(text.len()).any(|window| window == text.as_bytes())
}

#[gpui_kit::test]
fn the_keymap_and_a_saved_layout_are_written_as_pdf(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open_save_tab(&rig, cx);
    rig.click(cx, "layout-store-current-export-pdf");
    let current = saved_pdf(&rig, cx, out(&rig, "current.pdf"));
    assert!(holds(&current, "(Layer 0) Tj") && holds(&current, "by Pipette"));
    assert!(rig.exists(cx, "layout-store-exported"));

    save_as_label(&rig, cx, "one");
    rig.wait(cx, "the entry", |_, cx| entries(cx).len() == 1);
    let id = entries(cx)[0].id.clone();
    rig.click(cx, ElementId::Name(format!("layout-entry-export-{id}-pdf").into()));
    let saved = saved_pdf(&rig, cx, out(&rig, "saved.pdf"));
    assert!(holds(&saved, "(Layer 0) Tj"));

    // The Data window draws the save without the keyboard.
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    rig.click(cx, "disconnect-button");
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, "data-button"));
    rig.click(cx, "data-button");
    for node in ["nav-local".to_owned(), "nav-local-keyboards".to_owned(), format!("nav-kb-{uid}")] {
        let node = ElementId::Name(node.into());
        rig.wait(cx, "the tree", |rig, cx| rig.exists(cx, node.clone()));
        rig.click(cx, node);
    }
    let export = ElementId::Name(format!("layout-store-entry-export-pdf-{id}").into());
    rig.wait(cx, "the save", |rig, cx| rig.exists(cx, export.clone()));
    rig.click(cx, export);
    let drawn = saved_pdf(&rig, cx, out(&rig, "data.pdf"));
    assert!(holds(&drawn, "(Layer 0) Tj"));
}

/// A definition with layout options.
const WITH_OPTIONS: &str = include_str!("../fixtures/definitions/e2e_test_001.json");

#[gpui_kit::test]
fn the_layout_options_are_written_as_pdf(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    cx.update(|cx| drop(app_state(cx).session.read(cx).handle().open_dummy(WITH_OPTIONS.to_owned())));
    rig.wait(cx, "the keymap", |rig, cx| rig.exists(cx, "primary-pane"));
    rig.open_menu(cx);
    for (button, name) in [("layout-pdf-all-button", "all.pdf"), ("layout-pdf-current-button", "options.pdf")]
    {
        rig.click(cx, button);
        let options = saved_pdf(&rig, cx, out(&rig, name));
        // The header says what the options choose.
        assert!(holds(&options, "Bottom Section: ") && !holds(&options, "(Layer 0) Tj"), "{name}");
    }
}

#[gpui_kit::test]
fn the_menu_panel_ends_above_an_error_under_the_editor(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let bad = out(&rig, "bad.vil");
    std::fs::write(&bad, "{}").unwrap();
    rig.open_settings(cx);
    rig.click(cx, "overlay-import-vil");
    rig.choose_file(cx, bad);
    rig.wait(cx, "the error", |rig, cx| rig.exists(cx, "file-io-error-banner"));
    rig.frame(cx);
    rig.frame(cx);
    let panel = rig.find(cx, "overlay-panel").bounds();
    let band = rig.find(cx, "file-io-error-banner").bounds();
    assert!(panel.bottom() <= band.top(), "{panel:?} over {band:?}");
}

/// A name is changed on a line under it, not in a boxed field.
#[gpui_kit::test]
fn a_saved_layout_is_renamed_on_its_line(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open_save_tab(&rig, cx);
    save_as_label(&rig, cx, "Daily");
    rig.wait(cx, "the entry", |_, cx| !entries(cx).is_empty());
    let id = entries(cx)[0].id.clone();
    rig.click(cx, part("label", &id));
    let field = rig.find(cx, part("rename-input", &id)).bounds();
    assert_eq!(field.size.height, gpui_kit::px(20.));
}
