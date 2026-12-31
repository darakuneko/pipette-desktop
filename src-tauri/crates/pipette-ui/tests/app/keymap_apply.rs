// SPDX-License-Identifier: GPL-2.0-or-later
//! "Apply to keymap" of a Key Label: the tabs beside the keymap, the dialog
//! and the rewrite of every layer on the virtual keyboard.

use gpui_kit::TestAppContext;
use pipette_keyboard_stores::{KeyLabelSave, StoreContext, delete_key_label, save_key_label};
use pipette_services::events::Event;
use pipette_session::Slot;
use pipette_ui::state::{Inbound, app_state};
use tempfile::TempDir;

use crate::rig::{Rig, start_in};
use crate::wire::Plug;

/// Swaps what Q and W type, and says it can rewrite the keymap.
const SWAP: &str = r#"{"name":"Swap QW","keymapApplicable":true,"map":{"KC_Q":"w","KC_W":"q"}}"#;
/// The same swap, for display only.
const VIEW: &str = r#"{"name":"View QW","map":{"KC_Q":"w","KC_W":"q"}}"#;

const KC_A: u16 = 0x04;
const KC_Q: u16 = 0x14;
const KC_S: u16 = 0x16;
const KC_W: u16 = 0x1a;
const Q_AT: (usize, usize) = (1, 1);
const W_AT: (usize, usize) = (1, 2);
const TAB_PACK: &str = "keymap-pack-tab-simulation";
const TAB_BASE: &str = "keymap-pack-tab-base";
const APPLY: &str = "keymap-pack-apply-button";
const CONFIRM: &str = "keymap-apply-confirm-apply";
const DIALOG: &str = "keymap-apply-confirm-modal";

/// Starts the app with the two packs installed and connects the keyboard.
/// Returns the ids of the packs.
fn connect_with_packs(cx: &mut TestAppContext, plug: std::sync::Arc<Plug>) -> (Rig, String, String) {
    let dir = TempDir::new().unwrap();
    let stores = pipette_services::stores::context(dir.path(), std::sync::Arc::new(|_| {}));
    let mut files = Vec::new();
    for (file, text) in [("swap.json", SWAP), ("view.json", VIEW)] {
        let path = dir.path().join(file);
        std::fs::write(&path, text).unwrap();
        files.push(path);
    }
    pipette_keyboard_stores::import_key_label_files(&stores, &files);
    let entries = pipette_keyboard_stores::list_key_labels(&stores, false).unwrap();
    let id = |name: &str| {
        entries
            .iter()
            .find(|e| e.get("name").and_then(pipette_js_json::Value::as_str) == Some(name))
            .and_then(|e| e.id())
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    let (swap, view) = (id("Swap QW"), id("View QW"));
    let rig = start_in(cx, dir, plug);
    rig.connect(cx);
    assert_eq!((rig.plug.key(0, Q_AT.0, Q_AT.1), rig.plug.key(0, W_AT.0, W_AT.1)), (KC_Q, KC_W));
    (rig, swap, view)
}

/// Picks `layout` as the footer's select does.
fn pick(rig: &Rig, cx: &mut TestAppContext, layout: &str) {
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.pick_layout(layout, cx));
    });
    rig.settled(cx);
    rig.frame(cx);
}

fn layout(rig: &Rig, cx: &mut TestAppContext) -> String {
    let settings = rig.snapshot(cx).settings.clone().expect("settings");
    settings.prefs.keyboard_layout.to_string_lossy().into_owned()
}

fn label(rig: &Rig, cx: &mut TestAppContext) -> String {
    rig.label(cx, "layer-label")
}

fn selected(rig: &Rig, cx: &mut TestAppContext, id: &'static str) -> Option<bool> {
    rig.find(cx, id).selected()
}

fn disabled(rig: &Rig, cx: &mut TestAppContext, id: &'static str) -> bool {
    rig.find(cx, id).disabled() == Some(true)
}

fn open_dialog(rig: &Rig, cx: &mut TestAppContext) {
    rig.click(cx, APPLY);
    assert!(rig.exists(cx, DIALOG));
}

fn wait_done(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the rewrite", |rig, cx| !rig.exists(cx, DIALOG));
    rig.settled(cx);
    rig.frame(cx);
}

fn both(rig: &Rig) -> (u16, u16) {
    (rig.plug.key(0, Q_AT.0, Q_AT.1), rig.plug.key(0, W_AT.0, W_AT.1))
}

/// Exchanges two other keys, so that there is a step to undo.
fn make_history(rig: &Rig, cx: &mut TestAppContext) {
    rig.drag_keys(cx, (2, 1), (2, 2));
    rig.wait(cx, "the swap", |rig, cx| rig.snapshot(cx).history.undo.is_some());
    rig.settled(cx);
}

#[gpui_kit::test]
fn a_picked_pack_shows_its_simulation_read_only_and_default_is_the_keymap(cx: &mut TestAppContext) {
    let (rig, swap, _) = connect_with_packs(cx, Plug::new());
    assert!(!rig.exists(cx, TAB_PACK));
    pick(&rig, cx, &swap);
    assert_eq!(selected(&rig, cx, TAB_PACK), Some(true));
    assert_eq!(label(&rig, cx), "Preview - Layer 0");
    assert!(rig.exists(cx, APPLY));
    rig.click_key(cx, 1, 1);
    assert!(!rig.exists(cx, "selected-keycode"));

    rig.click(cx, TAB_BASE);
    assert_eq!(label(&rig, cx), "Layer 0");
    assert!(!rig.exists(cx, APPLY));
    rig.click_key(cx, 1, 1);
    assert!(rig.exists(cx, "selected-keycode"));
    // The simulation keeps no selection.
    rig.click(cx, TAB_PACK);
    assert!(!rig.exists(cx, "selected-keycode"));
    // The same layout picked again shows the simulation again.
    rig.click(cx, TAB_BASE);
    pick(&rig, cx, &swap);
    assert_eq!(selected(&rig, cx, TAB_PACK), Some(true));
}

#[gpui_kit::test]
fn a_keyboard_opened_with_a_pack_shows_the_default_tab(cx: &mut TestAppContext) {
    let (rig, swap, _) = connect_with_packs(cx, Plug::new());
    pick(&rig, cx, &swap);
    rig.click(cx, "disconnect-button");
    rig.connect(cx);
    rig.wait(cx, "the tabs", |rig, cx| rig.exists(cx, TAB_PACK));
    assert_eq!(selected(&rig, cx, TAB_BASE), Some(true));
}

#[gpui_kit::test]
fn a_pack_for_display_only_has_no_tabs(cx: &mut TestAppContext) {
    let (rig, _, view) = connect_with_packs(cx, Plug::new());
    pick(&rig, cx, &view);
    assert!(!rig.exists(cx, TAB_PACK) && !rig.exists(cx, APPLY));
}

#[gpui_kit::test]
fn apply_asks_first_then_rewrites_the_keymap_and_selects_qwerty(cx: &mut TestAppContext) {
    let (rig, swap, _) = connect_with_packs(cx, Plug::new());
    make_history(&rig, cx);
    pick(&rig, cx, &swap);
    open_dialog(&rig, cx);
    assert!(rig.exists(cx, "keymap-apply-confirm-save-recommendation"));
    rig.click(cx, "keymap-apply-confirm-cancel");
    assert!(!rig.exists(cx, DIALOG));
    assert_eq!(both(&rig), (KC_Q, KC_W));
    assert_eq!(layout(&rig, cx), swap);

    open_dialog(&rig, cx);
    rig.click(cx, CONFIRM);
    wait_done(&rig, cx);
    assert_eq!(both(&rig), (KC_W, KC_Q));
    assert_eq!(layout(&rig, cx), "qwerty");
    assert!(!rig.exists(cx, TAB_PACK));
    assert!(disabled(&rig, cx, "undo-button") && disabled(&rig, cx, "redo-button"));
    assert!(cx.update(|cx| app_state(cx).editor.read(cx).flash().is_some()));
}

#[gpui_kit::test]
fn a_write_that_fails_half_way_keeps_the_pack_and_empties_the_history(cx: &mut TestAppContext) {
    let (rig, swap, _) = connect_with_packs(cx, Plug::new());
    make_history(&rig, cx);
    pick(&rig, cx, &swap);
    // The write of W on layer 0, which comes after Q's.
    rig.plug.fail_once(&[0x05, 0, 1, 2]);
    open_dialog(&rig, cx);
    rig.click(cx, CONFIRM);
    wait_done(&rig, cx);
    assert_eq!(both(&rig), (KC_W, KC_W));
    assert!(rig.exists(cx, "keymap-apply-error"));
    assert_eq!(layout(&rig, cx), swap);
    assert_eq!(selected(&rig, cx, TAB_PACK), Some(true));
    assert!(rig.snapshot(cx).history.undo.is_none());
    // The next request takes the note away.
    open_dialog(&rig, cx);
    assert!(!rig.exists(cx, "keymap-apply-error"));
}

#[gpui_kit::test]
fn a_locked_keyboard_is_rewritten_without_an_unlock(cx: &mut TestAppContext) {
    let (rig, swap, _) = connect_with_packs(cx, Plug::new());
    assert!(!rig.plug.unlocked());
    pick(&rig, cx, &swap);
    open_dialog(&rig, cx);
    rig.click(cx, CONFIRM);
    wait_done(&rig, cx);
    assert_eq!(both(&rig), (KC_W, KC_Q));
    assert!(!rig.exists(cx, "unlock-dialog") && !rig.plug.unlocked());
}

#[gpui_kit::test]
fn a_keyboard_pulled_out_during_the_rewrite_leaves_no_dialog(cx: &mut TestAppContext) {
    let (rig, swap, _) = connect_with_packs(cx, Plug::new());
    pick(&rig, cx, &swap);
    open_dialog(&rig, cx);
    rig.plug.unplug_after(1);
    rig.click(cx, CONFIRM);
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, "tab-keyboard") && !rig.exists(cx, DIALOG));
    assert_eq!(both(&rig), (KC_W, KC_W));
    rig.plug.plug_in();
    rig.connect(cx);
    rig.wait(cx, "the tabs", |rig, cx| rig.exists(cx, TAB_PACK));
    // The keymap matches neither arrangement, so the pack stays chosen.
    assert_eq!(layout(&rig, cx), swap);
    assert!(!rig.exists(cx, "keymap-apply-error"));
}

#[gpui_kit::test]
fn analyze_and_the_dialog_are_off_while_the_rewrite_writes(cx: &mut TestAppContext) {
    let (rig, swap, _) = connect_with_packs(cx, Plug::new());
    pick(&rig, cx, &swap);
    open_dialog(&rig, cx);
    rig.plug.hold_writes(true);
    rig.click(cx, CONFIRM);
    assert!(disabled(&rig, cx, "status-analyze-button"));
    assert!(disabled(&rig, cx, CONFIRM) && disabled(&rig, cx, "keymap-apply-confirm-cancel"));
    rig.press(cx, "escape");
    assert!(rig.exists(cx, DIALOG));
    rig.plug.hold_writes(false);
    wait_done(&rig, cx);
    assert!(!disabled(&rig, cx, "status-analyze-button"));
}

#[gpui_kit::test]
fn picking_another_layout_closes_the_dialog(cx: &mut TestAppContext) {
    let (rig, swap, view) = connect_with_packs(cx, Plug::new());
    pick(&rig, cx, &swap);
    open_dialog(&rig, cx);
    pick(&rig, cx, &view);
    assert!(!rig.exists(cx, DIALOG));
    assert_eq!(both(&rig), (KC_Q, KC_W));
}

#[gpui_kit::test]
fn the_encoders_are_rewritten(cx: &mut TestAppContext) {
    let plug = Plug::new();
    plug.with_encoder([KC_Q, KC_W]);
    let (rig, swap, _) = connect_with_packs(cx, plug);
    pick(&rig, cx, &swap);
    open_dialog(&rig, cx);
    rig.click(cx, CONFIRM);
    wait_done(&rig, cx);
    assert_eq!(rig.plug.encoder(0), [KC_W, KC_Q]);
}

/// What a sync merge that rewrote the key labels tells the app.
fn synced_labels(rig: &Rig) {
    let event = Event::SyncUnitApplied { sync_unit: "key-labels".to_owned() };
    rig.inbound.send(Inbound::Service(event)).expect("the app runs");
}

fn stores(cx: &mut TestAppContext) -> StoreContext {
    cx.update(|cx| app_state(cx).backend().services.stores.clone())
}

#[gpui_kit::test]
fn a_pack_edited_by_a_sync_closes_the_dialog_and_the_new_map_is_applied(cx: &mut TestAppContext) {
    let (rig, swap, _) = connect_with_packs(cx, Plug::new());
    pick(&rig, cx, &swap);
    open_dialog(&rig, cx);
    // The other device made it an exchange of A and S.
    let input = KeyLabelSave {
        id: Some(swap.as_str().into()),
        name: "Swap QW".into(),
        map: pipette_js_json::parse(r#"{"KC_A":"s","KC_S":"a"}"#).unwrap(),
        keymap_applicable: true,
        uploader_name: None,
        composite_labels: None,
        hub_post_id: None,
        hub_updated_at: None,
        keep_current_name: false,
    };
    save_key_label(&stores(cx), &input).unwrap();
    synced_labels(&rig);
    rig.wait(cx, "the dialog to close", |rig, cx| !rig.exists(cx, DIALOG));
    assert_eq!(both(&rig), (KC_Q, KC_W));

    open_dialog(&rig, cx);
    rig.click(cx, CONFIRM);
    wait_done(&rig, cx);
    assert_eq!(both(&rig), (KC_Q, KC_W));
    assert_eq!((rig.plug.key(0, 2, 1), rig.plug.key(0, 2, 2)), (KC_S, KC_A));
}

#[gpui_kit::test]
fn a_pack_deleted_by_a_sync_closes_the_dialog_and_takes_the_tabs(cx: &mut TestAppContext) {
    let (rig, swap, _) = connect_with_packs(cx, Plug::new());
    pick(&rig, cx, &swap);
    open_dialog(&rig, cx);
    delete_key_label(&stores(cx), &swap.as_str().into()).unwrap();
    synced_labels(&rig);
    rig.wait(cx, "the dialog to close", |rig, cx| !rig.exists(cx, DIALOG) && !rig.exists(cx, TAB_PACK));
    assert_eq!(both(&rig), (KC_Q, KC_W));
}

/// An opened `.pipette` file is rewritten where it is: no keyboard is written.
#[gpui_kit::test]
fn an_opened_file_is_rewritten(cx: &mut TestAppContext) {
    let (rig, swap, _) = connect_with_packs(cx, Plug::new());
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.save("Home", None, cx));
    });
    rig.wait(cx, "the save", |_, cx| {
        cx.run_until_parked();
        cx.update(|cx| !app_state(cx).layouts.read(cx).entries().is_empty())
    });
    rig.plug.unplug();
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, "no-device-message"));
    rig.click(cx, "tab-file");
    rig.wait(cx, "the stored keyboard", |rig, cx| rig.exists(cx, ("pipette-keyboard-entry", 0usize)));
    rig.click(cx, ("pipette-keyboard-entry", 0usize));
    rig.click(cx, ("pipette-file-entry", 0usize));
    rig.wait(cx, "the file's keymap", |rig, cx| rig.exists(cx, "primary-pane"));
    rig.plug.taken();

    pick(&rig, cx, &swap);
    open_dialog(&rig, cx);
    rig.click(cx, CONFIRM);
    wait_done(&rig, cx);
    let keyboard = rig.snapshot(cx).keyboard.clone().expect("the file");
    let code = |row, col| keyboard.keycode_of(0, Slot::Key { row, col });
    assert_eq!((code(1, 1), code(1, 2)), (Some(i64::from(KC_W)), Some(i64::from(KC_Q))));
    assert_eq!(layout(&rig, cx), "qwerty");
    assert!(!rig.exists(cx, TAB_PACK));
    assert!(rig.plug.taken().is_empty());
}
