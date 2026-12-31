// SPDX-License-Identifier: GPL-2.0-or-later
//! A settings file written in place of a damaged one carries the names of the
//! fields changed since and the time of the last change (`_afterDamage`), and
//! no `_updatedAt`: the merge takes Drive's settings as the base, puts those
//! fields on top and uploads.

#![allow(clippy::unwrap_used, clippy::panic)]

mod execute_harness;
mod preflight_harness;

use std::fs;

use execute_harness::{Options, World};
use pipette_js_json::{Value, parse};
use pipette_sync::execute::SyncExecuteResult;
use pipette_sync::local_data::{collect_export_categories, export_text, import_local_data};
use pipette_sync::merge::add_to_stored;
use pipette_sync::scope::SyncScope;

const UNIT: &str = "keyboards/0xA/settings";
const DIR: &str = "sync/keyboards/0xA";
const FILE: &str = "sync/keyboards/0xA/pipette_settings.json";

/// Settings of another computer, newer than anything written here.
const DRIVE: &str = r#"{"_rev":1,"keyboardLayout":"german","autoAdvance":false,"layerNames":["Base","Nav"],
"typingTestResults":[{"date":"2026-01-01T00:00:00.000Z"}],"viewMatrix":{"0,0":{"row":3,"col":3}},
"analyze":{"fingerAssignments":{"0,0":"left-pinky"},"goalDays":20,"goalKeystrokes":2000,"goalHistory":[]},
"newer":"kept","_updatedAt":"2026-01-01T00:00:00.000Z"}"#;

/// The marker of a file whose fields were last changed after `DRIVE` was
/// written.
fn marker(fields: &str) -> String {
    format!(r#""_afterDamage":{{"at":"2026-06-01T00:00:00.000Z","fields":[{fields}]}}"#)
}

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
    let named =
        marker(r#""layerNames","typingTestResults","keymapScale","analyze.fingerAssignments","viewMatrix""#);
    let local = format!(
        r#"{{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true,"layerNames":["","Sym"],
        "typingTestResults":[{{"date":"2026-02-02T00:00:00.000Z"}}],"keymapScale":1.5,
        "analyze":{{"fingerAssignments":{{"0,1":"left-ring"}}}},{named}}}"#
    );
    let world = world(local).await;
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
    let named = marker(r#""keyboardLayout","autoAdvance","layerNames""#);
    let local = format!(
        r#"{{"_rev":1,"keyboardLayout":"dvorak","autoAdvance":true,"layerNames":["A","B"],{named}}}"#
    );
    let world = world(local).await;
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
        let local = format!(r#"{{"_rev":1,"keyboardLayout":"dvorak",{}}}"#, marker(r#""keyboardLayout""#));
        let world = world(local).await;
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
    let named = marker(r#""analyze.goalDays","analyze.goalKeystrokes","analyze.goalHistory""#);
    let local = format!(
        r#"{{"_rev":1,"analyze":{{"goalDays":5,"goalKeystrokes":500,
        "goalHistory":[{{"days":10,"keystrokes":1000,"effectiveFrom":"2026-05-01T00:00:00.000Z"}}]}},{named}}}"#
    );
    let world = world(local).await;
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

/// A change made on another computer after the last one here keeps its single
/// values; lists and maps are still added.
#[tokio::test]
async fn a_newer_drive_keeps_its_single_values() {
    let named = marker(r#""keymapScale","typingTestResults","analyze.goalDays","analyze.goalHistory""#);
    let local = format!(
        r#"{{"_rev":1,"keymapScale":1.5,"typingTestResults":[{{"date":"2026-02-02T00:00:00.000Z"}}],
        "analyze":{{"goalDays":5,"goalHistory":[{{"days":10,"keystrokes":1000,"effectiveFrom":"2026-05-01T00:00:00.000Z"}}]}},{named}}}"#
    );
    let world = world(local).await;
    let newer = DRIVE
        .replace("2026-01-01T00:00:00.000Z\"}", "2026-07-01T00:00:00.000Z\"}")
        .replace("\"newer\":", "\"keymapScale\":0.7,\"newer\":");
    world.seed_unit(UNIT, &bundle(&newer)).await;
    assert_eq!(world.upload(SyncScope::All).await, SyncExecuteResult::Completed);

    let merged = synced(&world);
    assert_eq!(merged["keymapScale"], 0.7);
    assert_eq!(merged["analyze"]["goalDays"], 20);
    assert_eq!(merged["analyze"]["goalHistory"], object("[]"));
    assert_eq!(merged["typingTestResults"].as_array().unwrap().len(), 2);
}

/// The merged file must be newer than what it was built from, even when
/// Drive's time is ahead of this clock.
#[tokio::test]
async fn the_merged_file_is_newer_than_drive() {
    let world = world(format!(r#"{{"_rev":1,{}}}"#, marker(r#""keymapScale""#))).await;
    let ahead = DRIVE.replace("2026-01-01T00:00:00.000Z\"}", "2999-01-01T00:00:00.000Z\"}");
    world.seed_unit(UNIT, &bundle(&ahead)).await;
    assert_eq!(world.upload(SyncScope::All).await, SyncExecuteResult::Completed);

    assert_eq!(synced(&world)["_updatedAt"], "2999-01-01T00:00:00.001Z");
}

/// A version that does not know the marker writes a time and keeps it: such a
/// file is the stored settings, and Drive never gets the marker passed on.
#[tokio::test]
async fn a_marker_beside_a_time_does_not_count_and_is_not_written_on() {
    let timed = format!(
        r#"{{"_rev":1,"keymapScale":1.5,{},"_updatedAt":"2025-01-01T00:00:00.000Z"}}"#,
        marker(r#""keymapScale""#)
    );
    // Drive is newer: it wins, and its own marker is left out.
    let remote = format!(
        r#"{{"_rev":1,"keymapScale":0.7,{},"_updatedAt":"2026-10-10T00:00:00.000Z"}}"#,
        marker(r#""keymapScale""#)
    );
    let older = world(timed.clone()).await;
    older.seed_unit(UNIT, &bundle(&remote)).await;
    assert_eq!(older.upload(SyncScope::All).await, SyncExecuteResult::Completed);
    let local = object(&older.read(FILE).unwrap());
    assert_eq!(local["keymapScale"], 0.7);
    assert!(local.get("_afterDamage").is_none(), "{local}");

    // This one is newer: it is sent, without the marker.
    let newer = timed.replace("2025-01-01", "2027-01-01");
    let sent = world(newer).await;
    sent.seed_unit(UNIT, &bundle(&remote)).await;
    assert_eq!(sent.upload(SyncScope::All).await, SyncExecuteResult::Completed);
    assert_eq!(synced(&sent)["keymapScale"], 1.5);
}

#[tokio::test]
async fn an_export_writes_a_marked_file_as_settled() {
    let world = world(format!(r#"{{"_rev":1,"keymapScale":1.5,{}}}"#, marker(r#""keymapScale""#))).await;
    let text = export_text(collect_export_categories(&world.ctx).unwrap(), 0);
    let file = object(&text);
    let settings = object(file["settings"]["0xA"]["files"]["pipette_settings.json"].as_str().unwrap());
    assert!(settings.get("_afterDamage").is_none(), "{settings}");
    assert_eq!(settings["_updatedAt"], "2026-06-01T00:00:00.000Z");
}

/// An export has a time and the marked file none, which must not let an old one
/// replace what was changed since the damage.
#[tokio::test]
async fn an_import_over_a_marked_file_puts_its_changes_on_the_imported_settings() {
    let world = world(format!(r#"{{"_rev":1,"keymapScale":1.5,{}}}"#, marker(r#""keymapScale""#))).await;
    let old =
        r#"{"_rev":1,"keyboardLayout":"german","keymapScale":0.7,"_updatedAt":"2025-01-01T00:00:00.000Z"}"#;
    let file = serde_json::json!({
        "version": 1,
        "settings": { "0xA": { "files": { "pipette_settings.json": old } } },
    });
    let file = parse(&file.to_string()).unwrap();
    assert_eq!(import_local_data(&world.ctx, &file).unwrap(), [UNIT]);

    let settings = object(&world.read(FILE).unwrap());
    assert_eq!(settings["keyboardLayout"], "german");
    assert_eq!(settings["keymapScale"], 1.5);
    // Drive has not been seen yet, so the file still must not outrank it.
    assert_eq!(settings["_afterDamage"]["fields"], serde_json::json!(["keymapScale"]));
    assert_eq!(settings["_afterDamage"]["base"], "2025-01-01T00:00:00.000Z");
    assert!(settings.get("_updatedAt").is_none(), "{settings}");
}

async fn imported_and_synced(import_time: &str) -> serde_json::Value {
    let world = world(format!(r#"{{"_rev":1,"keymapScale":1.5,{}}}"#, marker(r#""keymapScale""#))).await;
    world.seed_unit(UNIT, &bundle(DRIVE)).await;
    let old = serde_json::json!({
        "_rev": 1, "keyboardLayout": "french", "layerNames": ["Old"], "keymapScale": 0.7, "_updatedAt": import_time,
    });
    let file = serde_json::json!({
        "version": 1,
        "settings": { "0xA": { "files": { "pipette_settings.json": old.to_string() } } },
    });
    import_local_data(&world.ctx, &parse(&file.to_string()).unwrap()).unwrap();
    // An older export than the one taken changes nothing.
    let older = file.to_string().replace("french", "older").replace(import_time, "2020-01-01T00:00:00.000Z");
    assert!(import_local_data(&world.ctx, &parse(&older).unwrap()).unwrap().is_empty());
    assert_eq!(world.upload(SyncScope::All).await, SyncExecuteResult::Completed);
    synced(&world)
}

#[tokio::test]
async fn an_imported_export_older_than_drive_does_not_replace_what_drive_holds() {
    let settings = imported_and_synced("2025-01-01T00:00:00.000Z").await;
    assert_eq!(settings["keyboardLayout"], "german");
    assert_eq!(settings["layerNames"], serde_json::json!(["Base", "Nav"]));
    assert_eq!(settings["keymapScale"], 1.5);
}

#[tokio::test]
async fn an_imported_export_newer_than_drive_replaces_what_drive_holds() {
    let settings = imported_and_synced("2026-03-01T00:00:00.000Z").await;
    assert_eq!(settings["keyboardLayout"], "french");
    assert_eq!(settings["layerNames"], serde_json::json!(["Old"]));
    assert_eq!(settings["keymapScale"], 1.5);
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

/// The merged file is newer than the export too, or the same export taken once
/// more would replace the changes put on it.
#[tokio::test]
async fn an_export_from_a_later_clock_is_older_than_the_merged_file() {
    let settings = imported_and_synced("2099-01-01T00:00:00.000Z").await;
    assert_eq!(settings["_updatedAt"], "2099-01-01T00:00:00.001Z");
}
