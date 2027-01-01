// SPDX-License-Identifier: GPL-2.0-or-later
//! The File tab of the device list: the stored keyboards, their saved layouts
//! and opening one without the keyboard.

use gpui_kit::TestAppContext;
use pipette_keyboard_stores::{StoreContext, save_snapshot, snapshots_sync_unit};
use pipette_session::Mode;
use pipette_ui::state::app_state;

use crate::rig::{Rig, start};

fn stores(cx: &mut TestAppContext) -> StoreContext {
    cx.update(|cx| app_state(cx).backend().services.stores.clone())
}

fn saved_count(rig: &Rig, cx: &mut TestAppContext) -> usize {
    cx.run_until_parked();
    let _ = rig;
    cx.update(|cx| app_state(cx).layouts.read(cx).entries().len())
}

/// Saves a layout of the connected keyboard, then pulls it out: its uid.
fn save_and_unplug(rig: &Rig, cx: &mut TestAppContext, label: &'static str) -> String {
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().expect("a keyboard").uid();
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.save(label, None, cx));
    });
    rig.wait(cx, "the save", |rig, cx| saved_count(rig, cx) == 1);
    rig.plug.unplug();
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, "no-device-message"));
    uid
}

fn open_file_tab(rig: &Rig, cx: &mut TestAppContext) {
    rig.click(cx, "tab-keyboard");
    rig.click(cx, "tab-file");
}

fn wait_for_keyboard(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the stored keyboard", |rig, cx| rig.exists(cx, ("pipette-keyboard-entry", 0usize)));
}

#[gpui_kit::test]
fn with_nothing_saved_it_says_so_and_offers_a_file(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    open_file_tab(&rig, cx);
    rig.wait(cx, "the empty list", |rig, cx| rig.exists(cx, "no-file-message"));
    assert!(rig.exists(cx, "pipette-file-button"));
    assert!(!rig.exists(cx, ("pipette-keyboard-entry", 0usize)));
}

#[gpui_kit::test]
fn a_saved_keyboard_is_listed_only_while_it_is_not_connected(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.save("Home", None, cx));
    });
    rig.wait(cx, "the save", |rig, cx| saved_count(rig, cx) == 1);
    rig.click(cx, "disconnect-button");
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, "tab-keyboard"));
    open_file_tab(&rig, cx);
    rig.wait(cx, "the empty list", |rig, cx| rig.exists(cx, "no-file-message"));

    rig.plug.unplug();
    rig.wait(cx, "the loss", |rig, cx| rig.snapshot(cx).devices.is_empty());
    wait_for_keyboard(&rig, cx);
    assert_eq!(rig.label(cx, ("pipette-keyboard-entry", 0usize)), "Virtual Keyboard 1 saves");
}

#[gpui_kit::test]
fn a_keyboard_lists_its_saved_layouts_and_one_opens_as_a_file(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    save_and_unplug(&rig, cx, "Home");
    open_file_tab(&rig, cx);
    wait_for_keyboard(&rig, cx);
    rig.click(cx, ("pipette-keyboard-entry", 0usize));
    assert!(rig.exists(cx, "file-entries-content"));
    let label = rig.label(cx, ("pipette-file-entry", 0usize));
    assert!(label.starts_with("Home 2"), "{label}");
    assert!(rig.exists(cx, "pipette-file-button-entry"));
    // Back, then in again.
    rig.click(cx, "file-back-button");
    assert!(!rig.exists(cx, "file-entries-content"));
    rig.click(cx, ("pipette-keyboard-entry", 0usize));
    // Another tab starts from the keyboards.
    open_file_tab(&rig, cx);
    wait_for_keyboard(&rig, cx);
    rig.click(cx, ("pipette-keyboard-entry", 0usize));

    rig.click(cx, ("pipette-file-entry", 0usize));
    rig.wait(cx, "the file's keymap", |rig, cx| rig.exists(cx, "primary-pane"));
    let snapshot = rig.snapshot(cx);
    assert_eq!(snapshot.connection.mode(), Some(Mode::PipetteFile));
    assert_eq!(snapshot.file.as_ref().map(|f| f.label.as_str()), Some("Home"));
}

#[gpui_kit::test]
fn the_old_format_is_not_counted_and_a_sync_reads_the_list_again(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    let uid = save_and_unplug(&rig, cx, "Home");
    let stores = stores(cx);
    save_snapshot(&stores, &uid, "{}", "Virtual Keyboard", "old", Some(1.)).unwrap();
    open_file_tab(&rig, cx);
    wait_for_keyboard(&rig, cx);
    assert_eq!(rig.label(cx, ("pipette-keyboard-entry", 0usize)), "Virtual Keyboard 1 saves");

    save_snapshot(&stores, &uid, "not a keymap", "Virtual Keyboard", "broken", Some(2.)).unwrap();
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.sync_applied(&snapshots_sync_unit(&uid), cx));
    });
    rig.wait(cx, "the list read again", |rig, cx| {
        rig.label(cx, ("pipette-keyboard-entry", 0usize)) == "Virtual Keyboard 2 saves"
    });
    // A layout that is no keymap says why it does not open.
    rig.click(cx, ("pipette-keyboard-entry", 0usize));
    rig.click(cx, ("pipette-file-entry", 0usize));
    rig.wait(cx, "the error", |rig, cx| rig.exists(cx, "file-load-error"));
    assert!(rig.exists(cx, "file-entries-content"));
}
