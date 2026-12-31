// SPDX-License-Identifier: GPL-2.0-or-later
//! A settings file written in place of a damaged one carries the names of the
//! fields changed since (`_afterDamage`) and no `_updatedAt`: the merge takes
//! Drive's settings as the base, puts those fields on top and uploads.

#![allow(clippy::unwrap_used, clippy::panic)]

mod execute_harness;
mod preflight_harness;

use std::fs;

use execute_harness::{Options, World};
use pipette_js_json::{Value, parse};
use pipette_sync::execute::SyncExecuteResult;
use pipette_sync::merge::add_to_stored;
use pipette_sync::scope::SyncScope;

const UNIT: &str = "keyboards/0xA/settings";
const DIR: &str = "sync/keyboards/0xA";
const FILE: &str = "sync/keyboards/0xA/pipette_settings.json";

/// Settings of another computer, newer than anything written here.
const DRIVE: &str = r#"{"_rev":1,"keyboardLayout":"german","autoAdvance":false,"layerNames":["Base","Nav"],
"typingTestResults":[{"date":"2026-01-01T00:00:00.000Z"}],"viewMatrix":{"0,0":{"row":3,"col":3}},
"analyze":{"fingerAssignments":{"0,0":"left-pinky"},"goalDays":20,"goalKeystrokes":2000,"goalHistory":[]},
"newer":"kept","_updatedAt":"2030-01-01T00:00:00.000Z"}"#;

fn bundle(settings: &str) -> String {
    serde_json::json!({
        "type": "settings", "key": "0xA", "index": { "uid": "0xA", "entries": [] },
        "files": { "pipette_settings.json": settings },
    })
    .to_string()
}

async fn world(local: String) -> World {
    World::with(Options::default(), move |root| {
        fs::create_dir_all(root.join(DIR)).unwrap();
        fs::write(root.join(FILE), local).unwrap();
    })
    .await
}

fn object(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

/// The local file and what Drive holds, which must be the same.
fn synced(world: &World) -> serde_json::Value {
    let local = object(&world.read(FILE).unwrap());
    let remote = object(&world.drive_content(UNIT).unwrap());
    assert_eq!(object(remote["files"]["pipette_settings.json"].as_str().unwrap()), local);
    assert!(local.get("_afterDamage").is_none(), "{local}");
    assert!(local["_updatedAt"].is_string(), "{local}");
    local
}

#[tokio::test]
async fn takes_drive_as_the_base_and_puts_the_named_fields_on_top() {
    let local = r#"{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true,"layerNames":["","Sym"],
        "typingTestResults":[{"date":"2026-02-02T00:00:00.000Z"}],"keymapScale":1.5,
        "analyze":{"fingerAssignments":{"0,1":"left-ring"}},
        "_afterDamage":["layerNames","typingTestResults","keymapScale","analyze.fingerAssignments","viewMatrix"]}"#;
    let world = world(local.to_owned()).await;
    world.seed_unit(UNIT, &bundle(DRIVE)).await;
    assert_eq!(world.upload(SyncScope::All).await, SyncExecuteResult::Completed);

    let merged = synced(&world);
    // Not named, so Drive's.
    assert_eq!(merged["keyboardLayout"], "german");
    assert_eq!(merged["autoAdvance"], false);
    assert_eq!(merged["newer"], "kept");
    assert_eq!(merged["analyze"]["goalDays"], 20);
    // Named.
    assert_eq!(merged["keymapScale"], 1.5);
    assert_eq!(merged["layerNames"], object(r#"["Base","Sym"]"#));
    assert_eq!(
        merged["typingTestResults"],
        object(r#"[{"date":"2026-02-02T00:00:00.000Z"},{"date":"2026-01-01T00:00:00.000Z"}]"#)
    );
    assert_eq!(merged["analyze"]["fingerAssignments"], object(r#"{"0,0":"left-pinky","0,1":"left-ring"}"#));
    // A collection the file lacks was not seen, so it is not emptied.
    assert_eq!(merged["viewMatrix"], object(r#"{"0,0":{"row":3,"col":3}}"#));
}

#[tokio::test]
async fn a_file_with_every_field_named_is_the_local_state() {
    let local = r#"{"_rev":1,"keyboardLayout":"dvorak","autoAdvance":true,"layerNames":["A","B"],
        "_afterDamage":["keyboardLayout","autoAdvance","layerNames"]}"#;
    let world = world(local.to_owned()).await;
    world.seed_unit(UNIT, &bundle(DRIVE)).await;
    assert_eq!(world.upload(SyncScope::All).await, SyncExecuteResult::Completed);

    let merged = synced(&world);
    assert_eq!(merged["keyboardLayout"], "dvorak");
    assert_eq!(merged["autoAdvance"], true);
    assert_eq!(merged["layerNames"], object(r#"["A","B"]"#));
    assert_eq!(merged["newer"], "kept");
}

#[tokio::test]
async fn drive_without_settings_takes_the_file_as_it_is() {
    for remote in [None, Some("[1]")] {
        let local = r#"{"_rev":1,"keyboardLayout":"dvorak","_afterDamage":["keyboardLayout"]}"#;
        let world = world(local.to_owned()).await;
        if let Some(remote) = remote {
            world.seed_unit(UNIT, &bundle(remote)).await;
        }
        assert_eq!(world.upload(SyncScope::All).await, SyncExecuteResult::Completed, "{remote:?}");

        assert_eq!(synced(&world)["keyboardLayout"], "dvorak", "{remote:?}");
    }
}

/// The goal shown after the damage was the default, so what the file says was
/// retired is not the goal that was: Drive's is.
#[tokio::test]
async fn a_goal_set_after_the_damage_retires_the_goal_of_drive() {
    let local = r#"{"_rev":1,"analyze":{"goalDays":5,"goalKeystrokes":500,
        "goalHistory":[{"days":10,"keystrokes":1000,"effectiveFrom":"2026-05-01T00:00:00.000Z"}]},
        "_afterDamage":["analyze.goalDays","analyze.goalKeystrokes","analyze.goalHistory"]}"#;
    let world = world(local.to_owned()).await;
    world.seed_unit(UNIT, &bundle(DRIVE)).await;
    assert_eq!(world.upload(SyncScope::All).await, SyncExecuteResult::Completed);

    let analyze = synced(&world)["analyze"].clone();
    assert_eq!(analyze["goalDays"], 5);
    assert_eq!(analyze["goalKeystrokes"], 500);
    assert_eq!(
        analyze["goalHistory"],
        object(r#"[{"days":20,"keystrokes":2000,"effectiveFrom":"2026-05-01T00:00:00.000Z"}]"#)
    );
}

#[test]
fn adds_a_list_as_the_app_does() {
    let fixture = parse(include_str!("fixtures/settings_lists.json")).unwrap();
    let Some(Value::Array(cases)) = fixture.as_object().and_then(|o| o.get("cases")) else {
        panic!("no cases")
    };
    for case in cases {
        let case = case.as_object().unwrap();
        let field = case.get("field").unwrap().as_str().unwrap();
        let merged = add_to_stored(field, case.get("stored"), case.get("local"));
        assert_eq!(
            merged.as_ref(),
            case.get("merged"),
            "{}",
            pipette_js_json::stringify(&Value::Object(case.clone()))
        );
    }
}
