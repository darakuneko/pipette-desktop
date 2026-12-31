// SPDX-License-Identifier: GPL-2.0-or-later
// The steps of a write on the virtual keyboard: approval, the second look,
// the unlock, the backup and what must never happen.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::atomic::Ordering;

use common::{Answers, Rig, until};
use pipette_mcp_tools::{Cancel, Changed, Outcome};
use pipette_session::Slot;
use serde_json::{Value, json};

const KC_B: i64 = 0x0005;

fn change_first_key(keycode: &str) -> Value {
    json!({ "changes": [{ "layer": 0, "row": 0, "col": 0, "keycode": keycode }] })
}

fn set_first_key(rig: &Rig, keycode: u16) {
    let snapshot = rig.snap();
    let commands = rig.session.on(&snapshot);
    commands.set_keycode(0, Slot::Key { row: 0, col: 0 }, keycode, None).wait().unwrap().unwrap();
}

#[test]
fn set_keys_asks_saves_a_backup_writes_and_drops_the_history() {
    let rig = Rig::connected();
    // An edit of the user's, which the history holds.
    set_first_key(&rig, 0x0006);
    assert!(rig.snap().history.undo.is_some());

    let answer = rig.run("set_keys", change_first_key("KC_B")).unwrap();

    assert_eq!(answer["changed"], true);
    assert_eq!(
        answer["keys"],
        json!([{ "layer": 0, "row": 0, "col": 0, "before": "KC_C", "after": "KC_B" }])
    );
    assert_eq!(rig.key(0, 0, 0), KC_B);
    let request = rig.app.requests().remove(0);
    assert_eq!(request.tool, "set_keys");
    assert!(request.backup);
    let backups = rig.backups();
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0]["label"], "MCP: set_keys");
    assert_eq!(backups[0]["id"], answer["backupId"]);
    // The backup holds the keyboard as it was before the write.
    let user_data = rig.dir.path();
    let uid = rig.snap().keyboard.as_ref().unwrap().uid();
    let id = answer["backupId"].as_str().unwrap();
    let saved = pipette_services::mcp::backups::load(user_data, &uid, id).unwrap();
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["keymap"]["0,0,0"], 6);
    until("the history", || rig.snap().history.undo.is_none());
    assert_eq!(rig.app.done.load(Ordering::SeqCst), 1);
}

#[test]
fn a_write_that_changes_nothing_does_not_ask() {
    let rig = Rig::connected();
    set_first_key(&rig, 0x0005);

    let answer = rig.run("set_keys", change_first_key("KC_B")).unwrap();

    assert_eq!(answer, json!({ "changed": false }));
    assert!(rig.app.requests().is_empty());
}

#[test]
fn a_rejected_write_writes_nothing_and_saves_no_backup() {
    let rig = Rig::connected();
    let before = rig.key(0, 0, 0);
    *rig.app.answers.lock().unwrap() = Answers::Reject;

    let answer = rig.run("set_keys", change_first_key("KC_B"));

    assert_eq!(answer, Err("rejected by the user".into()));
    assert_eq!(rig.key(0, 0, 0), before);
    assert!(rig.backups().is_empty());
}

#[test]
fn values_changed_while_the_request_waited_refuse_it() {
    let rig = Rig::connected();
    *rig.app.answers.lock().unwrap() = Answers::Hold;
    let task = rig.spawn("set_keys", change_first_key("KC_B"), Cancel::new());
    until("the request", || rig.app.requests().len() == 1);

    set_first_key(&rig, 0x0007);
    rig.app.settle(Outcome::Approved);

    let error = rig.join(task).unwrap_err();
    assert!(error.starts_with("the values changed after the request was made"), "{error}");
    assert_eq!(rig.key(0, 0, 0), 0x0007);
    assert!(rig.backups().is_empty());
    assert_eq!(rig.app.done.load(Ordering::SeqCst), 1);
}

#[test]
fn a_disconnect_while_asking_takes_the_request_down() {
    let rig = Rig::connected();
    *rig.app.answers.lock().unwrap() = Answers::Hold;
    let task = rig.spawn("set_keys", change_first_key("KC_B"), Cancel::new());
    until("the request", || rig.app.requests().len() == 1);

    rig.disconnect();

    assert_eq!(rig.join(task), Err("the keyboard was disconnected before the user answered".into()));
    assert!(rig.app.token.lock().unwrap().as_ref().unwrap().is_cancelled());
}

#[test]
fn a_keyboard_opened_again_is_not_the_one_that_was_approved() {
    let rig = Rig::connected();
    let before = rig.key(0, 0, 0);
    *rig.app.answers.lock().unwrap() = Answers::Hold;
    let task = rig.spawn("set_keys", change_first_key("KC_B"), Cancel::new());
    until("the request", || rig.app.requests().len() == 1);

    // Both before the wait looks at the keyboard again.
    rig.disconnect();
    rig.connect();
    if rig.app.token.lock().unwrap().as_ref().is_some_and(|t| !t.is_cancelled()) {
        rig.app.settle(Outcome::Approved);
    }

    let error = rig.join(task).unwrap_err();
    assert!(
        error.starts_with("the keyboard shown in Pipette changed") || error.contains("disconnected"),
        "{error}"
    );
    assert_eq!(rig.key(0, 0, 0), before);
    assert!(rig.backups().is_empty());
}

#[test]
fn nothing_is_written_once_the_app_began_to_quit() {
    let rig = Rig::connected();
    let before = rig.key(0, 0, 0);
    *rig.app.answers.lock().unwrap() = Answers::Hold;
    let task = rig.spawn("set_keys", change_first_key("KC_B"), Cancel::new());
    until("the request", || rig.app.requests().len() == 1);

    rig.app.quitting.store(true, Ordering::SeqCst);

    assert_eq!(rig.join(task), Err("Pipette is quitting; nothing was written".into()));
    assert_eq!(rig.key(0, 0, 0), before);
    for tool in ["set_keys", "save_snapshot", "save_practice_text", "export_keymap"] {
        let args = json!({
            "changes": [{ "layer": 0, "row": 0, "col": 0, "keycode": "KC_B" }],
            "label": "l", "name": "n", "text": "some words", "format": "vil",
        });
        let answer = rig.run(tool, args);
        if tool == "set_keys" {
            assert!(answer.is_err(), "{tool}");
        } else {
            assert_eq!(answer, Err("Pipette is quitting; nothing was written".into()), "{tool}");
        }
    }
    assert!(rig.app.exports.lock().unwrap().is_empty());
}

#[test]
fn a_cancelled_call_writes_nothing() {
    let rig = Rig::connected();
    let before = rig.key(0, 0, 0);
    *rig.app.answers.lock().unwrap() = Answers::Hold;
    let cancel = Cancel::new();
    let task = rig.spawn("set_keys", change_first_key("KC_B"), cancel.clone());
    until("the request", || rig.app.requests().len() == 1);

    cancel.cancel();

    assert_eq!(
        rig.join(task),
        Err("cancelled: the client stopped waiting or the time ran out; nothing was written".into())
    );
    assert_eq!(rig.key(0, 0, 0), before);
}

fn macro_args(text: &str) -> Value {
    json!({ "index": 0, "actions": [["text", text], ["delay", 10], ["tap", "KC_A"]] })
}

#[test]
fn a_macro_waits_for_the_unlock_and_is_written() {
    let rig = Rig::connected();
    let task = rig.spawn("set_macro", macro_args("hi"), Cancel::new());
    until("the prompt", || rig.snap().unlock.is_some());

    rig.hold_unlock_keys();

    let answer = rig.join(task).unwrap();
    assert_eq!(answer["changed"], true);
    assert_eq!(answer["actions"], json!([["text", "hi"], ["delay", 10], ["tap", "KC_A"]]));
    let macros = rig.run("get_macros", json!({})).unwrap();
    assert_eq!(macros["macros"][0]["actions"], answer["actions"]);
}

#[test]
fn a_call_cancelled_during_the_unlock_writes_nothing_and_leaves_the_prompt() {
    let rig = Rig::connected();
    let cancel = Cancel::new();
    let task = rig.spawn("set_macro", macro_args("hi"), cancel.clone());
    until("the prompt", || rig.snap().unlock.is_some());

    cancel.cancel();

    assert_eq!(
        rig.join(task),
        Err("the unlock was cancelled: the client stopped waiting or the time ran out".into())
    );
    // The keyboard is still in the sequence and ignores every write, so the
    // prompt stays and an edit of the user's waits behind it.
    assert!(rig.snap().unlock.is_some());
    assert!(rig.device().get_state().unlock_in_progress);
    let before = rig.key(0, 0, 0);
    let snapshot = rig.snap();
    let mut edit = rig.session.on(&snapshot).set_keycode(0, Slot::Key { row: 0, col: 0 }, 0x0007, None);
    rig.session.flushed().wait().unwrap();
    assert!(edit.try_take().is_none());
    assert_eq!(rig.key(0, 0, 0), before);
    assert!(rig.backups().is_empty());

    rig.hold_unlock_keys();
    edit.wait().unwrap().unwrap();
    assert_eq!(rig.key(0, 0, 0), 0x0007);
    let macros = rig.run("get_macros", json!({})).unwrap();
    assert_ne!(macros["macros"][0]["actions"][0], json!(["text", "hi"]));
}

#[test]
fn macros_longer_than_the_buffer_are_refused() {
    let rig = Rig::connected();
    let size = rig.run("get_macros", json!({})).unwrap()["bufferSize"].as_u64().unwrap();
    let count = rig.run("get_macros", json!({})).unwrap()["count"].as_u64().unwrap();
    // With every macro's ending 0, one byte more than fits, whatever the
    // other macros hold.
    let long = "a".repeat(usize::try_from(size - count + 1).unwrap());
    let args = json!({ "index": 0, "actions": [["text", long]] });

    let error = rig.run("set_macro", args).unwrap_err();

    assert!(error.starts_with("the macros would take "), "{error}");
    assert!(error.ends_with(&format!("; this keyboard has {size}")), "{error}");
    assert!(rig.app.requests().is_empty());
}

#[test]
fn a_backup_restores_the_keyboard() {
    let rig = Rig::connected();
    let before = rig.key(0, 0, 0);
    let id = rig.run("set_keys", change_first_key("KC_B")).unwrap()["backupId"].clone();

    let task = rig.spawn("restore_snapshot", json!({ "id": id, "source": "backup" }), Cancel::new());
    until("the prompt", || rig.snap().unlock.is_some());
    rig.hold_unlock_keys();

    let answer = rig.join(task).unwrap();
    assert_eq!(answer["changed"], true, "{answer}");
    assert_eq!(answer["keys"], 1);
    assert_eq!(answer["sections"], json!([]));
    assert_eq!(rig.key(0, 0, 0), before);
    assert_eq!(rig.backups().len(), 2);
}

#[test]
fn layer_names_fingers_entries_and_settings_are_written() {
    let rig = Rig::connected();

    let answer = rig.run("set_layer_name", json!({ "layer": 1, "name": "Nav" })).unwrap();
    assert_eq!(answer, json!({ "changed": true, "layer": 1, "name": "Nav" }));
    assert_eq!(rig.snap().keyboard.as_ref().unwrap().layer_names()[1], "Nav");

    let args = json!({ "assignments": { "0,0": "left-ring" } });
    let answer = rig.run("set_finger_assignment", args.clone()).unwrap();
    assert_eq!(answer["fingerAssignments"], json!({ "0,0": "left-ring" }));
    let uid = rig.snap().keyboard.as_ref().unwrap().uid();
    assert_eq!(rig.app.changed.lock().unwrap().as_slice(), [Changed::Settings(uid)]);
    assert_eq!(rig.run("set_finger_assignment", args).unwrap(), json!({ "changed": false }));

    let combo = json!({ "index": 0, "keys": ["KC_A", "KC_B"], "output": "KC_ESCAPE" });
    let answer = rig.run("set_combo", combo).unwrap();
    assert_eq!(answer["entry"], json!({ "keys": ["KC_A", "KC_B"], "output": "KC_ESCAPE" }));
    let entries = rig.run("get_dynamic_entries", json!({})).unwrap();
    assert_eq!(entries["combo"][0], json!({ "index": 0, "keys": ["KC_A", "KC_B"], "output": "KC_ESCAPE" }));

    let answer = rig.run("set_qmk_setting", json!({ "qsid": 7, "value": 180 })).unwrap();
    assert_eq!(answer["value"], 180);
    let settings = rig.run("get_qmk_settings", json!({})).unwrap();
    let term = settings["settings"].as_array().unwrap().iter().find(|s| s["qsid"] == 7).unwrap();
    assert_eq!(term["value"], 180);
}

#[test]
fn snapshots_practice_texts_and_exports_are_saved() {
    let rig = Rig::connected();

    let saved = rig.run("save_snapshot", json!({ "label": "start" })).unwrap();
    assert_eq!(saved["saved"], true);
    let listed = rig.run("list_snapshots", json!({})).unwrap();
    assert_eq!(listed["snapshots"][0]["label"], "start");
    set_first_key(&rig, 0x0007);
    let diff = rig.run("diff_snapshot", json!({ "id": saved["id"] })).unwrap();
    assert_eq!(diff["differenceCount"], 1);
    assert_eq!(diff["differences"][0]["current"], "KC_D");

    let text = rig.run("save_practice_text", json!({ "name": "one", "text": "alpha beta" })).unwrap();
    assert_eq!(text["wordCount"], 2);
    let uid = rig.snap().keyboard.as_ref().unwrap().uid();
    assert_eq!(rig.app.changed.lock().unwrap().as_slice(), [Changed::Snapshots(uid), Changed::PracticeTexts]);
    assert_eq!(
        rig.run("save_practice_text", json!({ "name": "one", "text": "alpha" })),
        Err("the practice text could not be saved: a practice text with this name already exists; choose another name".into())
    );

    let exported = rig.run("export_keymap", json!({ "format": "vil" })).unwrap();
    assert_eq!(exported, json!({ "saved": true, "format": "vil", "path": "/chosen/keymap.vil" }));
    let (name, text) = rig.app.exports.lock().unwrap().remove(0);
    assert!(name.ends_with("_current"), "{name}");
    assert!(text.unwrap().contains("\"vial_protocol\""));
}

#[test]
fn every_declared_tool_is_answered() {
    let rig = common::start();
    assert_eq!(pipette_mcp_wire::TOOLS.len(), 41);
    for (tool, _) in pipette_mcp_wire::TOOLS {
        if let Err(error) = rig.run(tool, json!({})) {
            assert!(!error.starts_with("unknown tool"), "{tool}: {error}");
        }
    }
    assert_eq!(rig.run("no_such_tool", json!({})), Err("unknown tool no_such_tool".into()));
    assert_eq!(rig.run("ping", Value::Null), Ok(json!({ "pong": true, "appVersion": "1.2.3" })));
}

/// Unlocks the keyboard and writes `start` as the beginning of its macro
/// memory.
fn holding_macros(rig: &Rig, start: &[u8]) {
    let snapshot = rig.snap();
    rig.session.on(&snapshot).request_unlock(false);
    rig.session.flushed().wait().unwrap();
    rig.hold_unlock_keys();
    let mut buffer = vec![0; snapshot.keyboard.as_ref().unwrap().data.macro_buffer_size];
    buffer[..start.len()].copy_from_slice(start);
    rig.session.on(&rig.snap()).set_macros(buffer, None).wait().unwrap().unwrap();
}

fn macro_memory(rig: &Rig, length: usize) -> Vec<f64> {
    rig.snap().keyboard.as_ref().unwrap().data.macro_buffer[..length].to_vec()
}

#[test]
fn a_macro_that_holds_data_that_cannot_be_shown_takes_only_an_empty_list() {
    // Macro 0 is `a` and a control sequence, macro 1 only the sequence.
    let start = [0x61, 1, 8, 0, 1, 8, 0];
    for (index, cleared) in [(0, [0.0, 1.0, 8.0, 0.0, 0.0]), (1, [97.0, 1.0, 8.0, 0.0, 0.0])] {
        let rig = Rig::connected();
        holding_macros(&rig, &start);
        let new = json!({ "index": index, "actions": [["text", "x"]] });

        let error = rig.run("set_macro", new).unwrap_err();

        assert!(error.contains("Clear in the macro editor"), "{error}");
        assert!(rig.app.requests().is_empty());
        let none = json!({ "index": index, "actions": [] });
        assert_eq!(rig.run("set_macro", none).unwrap()["changed"], true);
        assert_eq!(rig.app.requests().len(), 1);
        assert_eq!(macro_memory(&rig, 5), cleared, "macro {index}");
    }
}

#[test]
fn the_macros_not_given_are_written_back_byte_for_byte() {
    // A line feed, which the firmware types, and a control sequence that no
    // action stands for.
    let rig = Rig::connected();
    holding_macros(&rig, &[0x61, 0x0a, 1, 8, 0, 0]);

    rig.run("set_macro", json!({ "index": 1, "actions": [["text", "x"]] })).unwrap();

    assert_eq!(macro_memory(&rig, 7), [97.0, 10.0, 1.0, 8.0, 0.0, 120.0, 0.0]);
}
