// SPDX-License-Identifier: GPL-2.0-or-later
//! The upgrade of the saved layouts of the format before, as their keyboard
//! connects, and of their Hub posts.

use std::sync::Arc;

use gpui_kit::TestAppContext;
use pipette_hub::fake::FakeHub;
use pipette_js_json::Value;
use pipette_keyboard_stores::{list_snapshots, load_snapshot, save_snapshot, set_snapshot_hub_post_id};
use pipette_ui::state::app_state;

use crate::rig::{start, start_online};

const ALICE: &str = "alice@example.com";

/// The uid of the virtual keyboard.
const UID: &str = "0x004b504754524956";

/// A layout file of the format before: without its version and definition.
const OLD: &str = r#"{"uid":"0x004b504754524956","keymap":{"0,0,0":4},"encoderLayout":{},"macros":[],
    "layoutOptions":0,"tapDance":[],"combo":[],"keyOverride":[],"altRepeatKey":[],"qmkSettings":{}}"#;

/// The `vilVersion` and body of each saved layout.
fn stored(cx: &mut TestAppContext) -> Vec<(Option<f64>, Value)> {
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    list_snapshots(&stores, UID)
        .unwrap()
        .iter()
        .map(|entry| {
            let version = match entry.get("vilVersion") {
                Some(Value::Number(n)) => Some(*n),
                _ => None,
            };
            let id = entry.id().unwrap().to_string_lossy().into_owned();
            let body = load_snapshot(&stores, UID, &id).unwrap();
            (version, pipette_js_json::parse(&body).unwrap())
        })
        .collect()
}

fn upgraded((version, body): &(Option<f64>, Value)) -> bool {
    let body = body.as_object().expect("a file");
    *version == Some(2.0)
        && body.get("version") == Some(&Value::Number(2.0))
        && body.get("definition").is_some()
}

#[gpui_kit::test]
fn saved_layouts_of_the_format_before_are_upgraded_as_the_keyboard_connects(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    for label in ["one", "two"] {
        save_snapshot(&stores, UID, OLD, "Virtual Keyboard", label, None).unwrap();
    }
    assert!(stored(cx).iter().all(|layout| !upgraded(layout)));

    rig.connect(cx);
    rig.wait(cx, "the upgrade", |_, cx| {
        let now = stored(cx);
        now.len() == 2 && now.iter().all(upgraded)
    });
    rig.wait(cx, "the editor", |rig, cx| !rig.exists(cx, "connecting-overlay"));
}

#[gpui_kit::test]
fn the_post_of_an_upgraded_layout_is_written_again(cx: &mut TestAppContext) {
    let hub = Arc::new(FakeHub::new());
    hub.set_user(ALICE, Some("Alice"), None);
    let post = hub.seed_post(ALICE, "one", Some("Virtual Keyboard"), None);
    let post = post.as_object().and_then(|p| p.get("id")).and_then(Value::as_str).unwrap().to_owned();
    let rig = start_online(cx, r#"{"hubEnabled": true}"#, &hub, ALICE);
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    let entry = save_snapshot(&stores, UID, OLD, "Virtual Keyboard", "one", None).unwrap();
    let id = entry.id().unwrap().to_string_lossy().into_owned();
    set_snapshot_hub_post_id(&stores, UID, &id, Some(&post)).unwrap();
    let writes = || hub.requests().iter().filter(|r| r.op == Some("files.update")).count();

    rig.connect(cx);
    rig.wait(cx, "the post written again", |_, _| writes() == 1);
    assert!(upgraded(&stored(cx)[0]));
}
