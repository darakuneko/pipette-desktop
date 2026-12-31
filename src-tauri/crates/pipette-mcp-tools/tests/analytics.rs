// SPDX-License-Identifier: GPL-2.0-or-later
// The analytics tools against what the web app's tools answered from the same
// rows (tests/fixtures/analytics.json, recorded by
// scripts/port-goldens/pipette-mcp-tools.ts).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use pipette_keyboard_stores::{SETTINGS_ETAG_ABSENT, write_pipette_settings};
use pipette_typing_analytics::keymap_snapshots::save_snapshot_request;
use serde_json::{Value, json};

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/analytics.json")).unwrap()
}

#[test]
fn the_analytics_tools_answer_as_the_web_app_does() {
    let fixture = fixture();
    let rig = common::start();
    let data = &fixture["data"];
    let analytics = &rig.services.analytics;
    let ready = rig.runtime.block_on(analytics.ready()).unwrap();
    let hash = ready.machine_hash.clone();
    let rows = data["rows"].as_str().unwrap().replace("\"OWN\"", &format!("\"{hash}\""));
    ready.db.call_blocking(move |db| db.apply_day_jsonl(&rows)).unwrap().unwrap();
    let snapshot = pipette_js_json::parse(&data["keymapSnapshot"].to_string()).unwrap();
    save_snapshot_request(analytics.user_data(), &snapshot, || Ok(hash.clone()), 0);
    let uid = data["uid"].as_str().unwrap();
    let settings = data["settings"].to_string();
    write_pipette_settings(&rig.services.stores, uid, &settings, SETTINGS_ETAG_ABSENT).unwrap();

    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() > 50);
    let mut differences = Vec::new();
    for case in cases {
        let tool = case["tool"].as_str().unwrap();
        let actual = match rig.run(tool, case["args"].clone()) {
            Ok(result) => json!({ "result": result }),
            Err(error) => json!({ "error": error }),
        };
        if actual != case["response"] {
            differences
                .push(format!("{tool} {}\n  web:  {}\n  here: {actual}", case["args"], case["response"]));
        }
    }
    assert!(differences.is_empty(), "{} differ:\n{}", differences.len(), differences.join("\n"));
}
