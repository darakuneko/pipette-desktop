// SPDX-License-Identifier: GPL-2.0-or-later
//! A last keyboard that the session restored before the app's models
//! subscribed to it: they take it all the same.

use gpui_kit::TestAppContext;
use pipette_js_json::Value;
use pipette_keyboard_stores::list_snapshots;
use pipette_ui::state::app_state;
use serde_json::json;
use tempfile::TempDir;

use crate::mcp::Client;
use crate::rig::start_restored;
use crate::wire::Plug;

/// The uid of the virtual keyboard.
const UID: &str = "0x004b504754524956";

/// A layout file of the format before: without its version and definition.
const OLD: &str = r#"{"uid":"0x004b504754524956","keymap":{"0,0,0":4},"encoderLayout":{},"macros":[],
    "layoutOptions":0,"tapDance":[],"combo":[],"keyOverride":[],"altRepeatKey":[],"qmkSettings":{}}"#;

/// The userData directory of an app that left the virtual keyboard connected
/// in the view `view`, with a layout of the format before and a Key Label that
/// is not installed.
fn left_behind(view: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let last = json!({ "vendorId": 31353, "productId": 61539, "serialNumber": "vial:f64c2b3c" });
    let config = json!({ "mcpEnabled": true, "restoreLastSession": true, "lastDevice": last });
    write("config.json", &config.to_string());
    let keyboard = format!("sync/keyboards/{UID}");
    let settings = json!({ "_rev": 1, "keyboardLayout": "not-installed", "viewMode": view });
    write(&format!("{keyboard}/pipette_settings.json"), &settings.to_string());
    let entry = json!({ "id": "one", "label": "one", "filename": "one.pipette",
        "savedAt": "2026-01-02T03:04:05.000Z" });
    let index = json!({ "uid": UID, "entries": [entry] });
    write(&format!("{keyboard}/snapshots/index.json"), &index.to_string());
    write(&format!("{keyboard}/snapshots/one.pipette"), OLD);
    dir
}

// In the editor the restored session does not change again, so these have only
// what they are told as they subscribe.
#[gpui_kit::test]
fn the_models_know_a_keyboard_restored_before_they_subscribed(cx: &mut TestAppContext) {
    let rig = start_restored(cx, left_behind("editor"), Plug::new());

    // The saved layouts are listed and brought to this format.
    rig.wait(cx, "the saved layouts", |_, cx| {
        cx.update(|cx| app_state(cx).layouts.read(cx).entries().iter().any(|e| e.label == "one"))
    });
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    rig.wait(cx, "the upgrade", |_, _| {
        let entries = list_snapshots(&stores, UID).unwrap();
        entries.iter().all(|entry| matches!(entry.get("vilVersion"), Some(Value::Number(n)) if *n == 2.0))
    });
    rig.wait(cx, "the missing label", |rig, cx| rig.exists(cx, "missing-key-label-dialog"));
    let status = Client::ask(&rig, cx, "get_status", json!({})).reply(&rig, cx);
    assert_eq!(status["result"]["shown"], true, "{status}");
}

#[gpui_kit::test]
fn the_typing_view_of_a_keyboard_restored_first_comes_back(cx: &mut TestAppContext) {
    let rig = start_restored(cx, left_behind("typingTest"), Plug::new());
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the typing test", |rig, cx| rig.exists(cx, "typing-words"));
}
