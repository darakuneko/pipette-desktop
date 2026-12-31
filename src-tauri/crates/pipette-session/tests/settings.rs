// SPDX-License-Identifier: GPL-2.0-or-later
// A keyboard's settings: patches with their etag retry, the queue they share
// with snapshot writes, and reading them again after a sync merge
// (src/tauri-shim/api/settings.ts, key-queue.ts and
// use-device-prefs-reload.test.ts).

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use pipette_js_json::{Object, Value, parse};
use pipette_session::*;

fn file(extra: &str) -> String {
    format!("{{\"_rev\":1,\"keyboardLayout\":\"qwerty\",\"autoAdvance\":true,\"layerNames\":[]{extra}}}")
}

fn with_file(extra: &str) -> Harness {
    let mut h = Harness::new();
    h.files.put(UID, &file(extra));
    h.connect();
    h
}

fn prefs(h: &Harness) -> pipette_keyboard_data::ValidatedPrefs {
    h.snap().settings.clone().unwrap().prefs.clone()
}

fn merged_sync(h: &mut Harness, extra: &str) {
    h.files.put(UID, &file(extra));
    h.session.sync_unit_applied(format!("keyboards/{UID}/settings"));
    h.run();
}

fn number(n: f64) -> Value {
    Value::Number(n)
}

#[test]
fn a_keyboard_without_a_file_shows_the_app_defaults_and_the_first_patch_makes_one() {
    let setup = Setup::default();
    setup.app.put("defaultKeyboardLayout", text("dvorak"));
    setup.app.put("defaultAutoAdvance", Value::Bool(false));
    setup.app.put("defaultQuickSelect", Value::Bool(true));
    let mut h = setup.start();
    h.connect();
    let shown = prefs(&h);
    assert_eq!(shown.keyboard_layout.as_str(), Some("dvorak"));
    assert!(!shown.auto_advance && shown.quick_select && shown.layer_panel_open);
    assert_eq!((shown.keymap_scale, shown.view_mode), (1.0, "editor"));
    assert!(shown.typing_test_save_unnamed && shown.typing_test_settings_panel_open);
    assert!(!shown.typing_record_enabled && shown.layer_hover_preview && shown.entry_hover_preview);
    assert_eq!(h.files.content(UID), None);

    h.patch("layerPanelOpen", Value::Bool(false)).unwrap();
    let written = h.settings_file(UID);
    assert_eq!(written.get("keyboardLayout"), Some(&text("dvorak")));
    assert_eq!(written.get("autoAdvance"), Some(&Value::Bool(false)));
    assert_eq!(written.get("layerPanelOpen"), Some(&Value::Bool(false)));
    assert!(written.get("_updatedAt").is_some());
    // Only what the patch names is pinned.
    assert_eq!(written.get("quickSelect"), None);
}

#[test]
fn an_edit_during_a_sync_merge_keeps_both() {
    let mut h = with_file("");
    h.files.merge_before_write(&file(",\"quickSelect\":true"));
    h.patch("keymapScale", number(1.5)).unwrap();
    let written = h.settings_file(UID);
    assert_eq!(written.get("quickSelect"), Some(&Value::Bool(true)));
    assert_eq!(written.get("keymapScale"), Some(&number(1.5)));

    // The same for a layer name, which the edit path saves.
    h.files.merge_before_write(&file(",\"autoAdvance\":false,\"layerNames\":[\"Far\"]"));
    let ticket = h.on().set_layer_name(1, "Near".into());
    h.answer(ticket).unwrap();
    let written = h.settings_file(UID);
    assert_eq!(written.get("autoAdvance"), Some(&Value::Bool(false)));
    // The other layers keep what the merge brought.
    assert_eq!(written.get("layerNames"), Some(&parse("[\"Far\",\"Near\",\"\",\"\"]").unwrap()));
}

#[test]
fn a_file_that_keeps_changing_is_given_up_on() {
    let mut h = with_file("");
    for _ in 0..MAX_PATCH_ATTEMPTS {
        h.files.merge_before_write(&file(""));
    }
    assert_eq!(h.patch("keymapScale", number(1.5)), Err(PatchError::KeptChanging));
    assert_eq!(h.settings_file(UID).get("keymapScale"), None);
    h.files.fail_writes(true);
    assert_eq!(h.patch("keymapScale", number(1.6)), Err(PatchError::Io("the disk is full".into())));
}

#[test]
fn a_patch_that_would_not_be_a_settings_file_is_refused() {
    let mut h = with_file("");
    assert_eq!(h.patch("autoAdvance", text("yes")), Err(PatchError::Invalid));
    assert!(prefs(&h).auto_advance);
    assert!(h.files.writes().is_empty());
}

#[test]
fn patches_without_a_keyboard_are_refused() {
    let mut h = Harness::new();
    assert_eq!(h.patch("autoAdvance", Value::Bool(false)), Err(PatchError::InvalidUid));
}

#[test]
fn values_are_kept_in_range() {
    let mut h = with_file("");
    for (key, given, stored) in [
        ("keymapScale", 5.0, 2.0),
        ("keymapScale", 0.34, 0.3),
        ("keyEditorZoom", 500.0, 200.0),
        ("layerHoverPreviewDelayMs", -5.0, 0.0),
        ("layerHoverAutoSwitchMs", 10.4, 300.0),
    ] {
        h.patch(key, number(given)).unwrap();
        assert_eq!(h.settings_file(UID).get(key), Some(&number(stored)), "{key} {given}");
    }
}

#[test]
fn patches_apply_in_order_behind_the_other_writes_of_the_keyboard() {
    let mut h = with_file("");
    let order: Arc<Mutex<Vec<String>>> = Arc::default();
    let (release, held) = mpsc::channel::<()>();
    let log = order.clone();
    let files = h.files.clone();
    // A snapshot write under the same uid, still running.
    let snapshot = h.session.queue().submit(UID, move || {
        held.recv_timeout(Duration::from_secs(5)).unwrap();
        log.lock().unwrap().push(format!("snapshot after {} writes", files.writes().len()));
    });
    let tickets: Vec<_> = [1.1, 1.2, 1.3]
        .into_iter()
        .map(|scale| {
            let mut patch = Object::new();
            patch.insert("keymapScale", number(scale));
            h.session.patch_settings(UID, patch)
        })
        .collect();
    h.driver.run_pending();
    // Shown at once, written once the snapshot is.
    assert_eq!(prefs(&h).keymap_scale, 1.3);
    assert!(h.files.writes().is_empty());
    release.send(()).unwrap();
    snapshot.wait().unwrap();
    for ticket in tickets {
        assert_eq!(ticket.wait(), Ok(Ok(())));
    }
    assert_eq!(*order.lock().unwrap(), ["snapshot after 0 writes"]);
    assert_eq!(h.files.writes().len(), 3);
    assert_eq!(h.settings_file(UID).get("keymapScale"), Some(&number(1.3)));
}

#[test]
fn a_store_write_asked_after_a_patch_runs_after_it() {
    let mut h = with_file("");
    let mut patch = Object::new();
    patch.insert("keymapScale", number(1.5));
    let patched = h.session.patch_settings(UID, patch);
    let files = h.files.clone();
    let seen = h.session.store_write(UID.into(), move || files.writes().len());
    h.driver.run_pending();
    assert_eq!(seen.wait(), Ok(1));
    assert_eq!(patched.wait(), Ok(Ok(())));
}

#[test]
fn a_rename_after_a_sync_merge_starts_from_the_merged_names() {
    let mut h = with_file("");
    merged_sync(&mut h, ",\"layerNames\":[\"Far\",\"Away\"]");
    let ticket = h.on().set_layer_name(2, "Near".into());
    h.answer(ticket).unwrap();
    let names = h.settings_file(UID).get("layerNames").cloned().unwrap();
    assert_eq!(names, parse("[\"Far\",\"Away\",\"Near\",\"\"]").unwrap());
}

#[test]
fn a_merge_before_any_keyboard_does_nothing_and_a_file_keeps_its_own_names() {
    let mut h = Harness::new();
    h.session.sync_unit_applied(format!("keyboards/{UID}/settings"));
    h.run();
    assert!(h.snap().settings.is_none());
    let ticket = h.session.open_file(
        format!(
            r#"{{"version":2,"uid":"{UID}","keymap":{{"0,0,0":4}},"encoderLayout":{{}},"macros":[],"layoutOptions":0,"tapDance":[],"combo":[],"keyOverride":[],"altRepeatKey":[],"qmkSettings":{{}},"layerNames":["Mine"],"definition":{{"matrix":{{"rows":1,"cols":1}},"layouts":{{"keymap":[["0,0"]]}}}}}}"#
        ),
        "n".into(),
        "l".into(),
    );
    h.answer(ticket).unwrap();
    merged_sync(&mut h, ",\"layerNames\":[\"Theirs\"]");
    assert_eq!(h.keyboard().layer_names(), ["Mine"]);
}

#[test]
fn the_view_to_restore_follows_the_settings_once_the_lock_is_known() {
    for (stored, mode) in [
        ("", None),
        (",\"viewMode\":\"typingTest\"", Some(TypingMode::Test)),
        (",\"viewMode\":\"typingView\"", Some(TypingMode::View)),
    ] {
        let h = with_file(stored);
        assert_eq!(h.snap().typing_mode_to_restore(), mode, "{stored}");
    }
    let mut h = Harness::new();
    h.rig.fail(&[0xfe, 0x05], 0, 2);
    h.files.put(UID, &file(",\"viewMode\":\"typingTest\""));
    h.connect();
    assert_eq!(h.snap().typing_mode_to_restore(), None);
}

#[test]
fn a_quit_writes_what_is_queued() {
    let mut h = with_file("");
    let mut patch = Object::new();
    patch.insert("keymapScale", number(1.5));
    let patched = h.session.patch_settings(UID, patch);
    let quit = h.session.shutdown();
    h.driver.run_pending();
    assert_eq!(quit.wait(), Ok(()));
    assert_eq!(patched.wait(), Ok(Ok(())));
    assert_eq!(h.settings_file(UID).get("keymapScale"), Some(&number(1.5)));
}

#[test]
fn a_sync_merge_is_shown_except_for_the_session_fields() {
    let mut h = with_file("");
    let layer_names = h.keyboard().layer_names();
    assert_eq!(layer_names, ["", "", "", ""]);
    merged_sync(
        &mut h,
        ",\"layerNames\":[\"Sync\"],\"keymapScale\":1.4,\"viewMode\":\"typingTest\",\"typingRecordEnabled\":true,\"typingTestViewOnly\":true",
    );
    let shown = prefs(&h);
    assert_eq!(shown.keymap_scale, 1.4);
    assert_eq!(h.keyboard().layer_names(), ["Sync", "", "", ""]);
    assert_eq!(
        (shown.view_mode, shown.typing_record_enabled, shown.typing_test_view_only),
        ("editor", false, false)
    );
    assert!(h.snap().unlock.is_none());
    // Nothing is written back.
    assert!(h.files.writes().is_empty());
}

#[test]
fn another_keyboard_another_unit_and_an_unreadable_file_change_nothing() {
    let mut h = with_file("");
    h.files.put(UID, &file(",\"keymapScale\":1.4"));
    for unit in [format!("keyboards/{OTHER_UID}/settings"), format!("keyboards/{UID}/snapshots")] {
        h.session.sync_unit_applied(unit);
        h.run();
        assert_eq!(prefs(&h).keymap_scale, 1.0);
    }
    h.files.put(UID, "not json");
    h.session.sync_unit_applied(format!("keyboards/{UID}/settings"));
    h.run();
    assert_eq!(prefs(&h).keymap_scale, 1.0);
}

#[test]
fn a_reload_reads_behind_the_saves_before_it() {
    let mut h = with_file("");
    h.files.put(UID, &file(",\"keymapScale\":1.4"));
    let mut patch = Object::new();
    patch.insert("keymapScale", number(1.8));
    let patched = h.session.patch_settings(UID, patch);
    h.session.sync_unit_applied(format!("keyboards/{UID}/settings"));
    h.run();
    assert_eq!(patched.wait(), Ok(Ok(())));
    assert_eq!(prefs(&h).keymap_scale, 1.8);
}

#[test]
fn a_typing_mode_and_the_tab_reorder_hold_their_fields_until_they_end() {
    let mut h = with_file("");
    h.unlock();
    h.on().set_typing_mode(Some(TypingMode::Test));
    h.run();
    merged_sync(&mut h, ",\"typingTestLanguage\":\"french\",\"keymapScale\":1.4");
    assert_eq!(prefs(&h).typing_test_language, None);
    assert_eq!(prefs(&h).keymap_scale, 1.4);
    h.on().set_typing_mode(None);
    h.run();
    assert_eq!(prefs(&h).typing_test_language.as_ref().and_then(|l| l.as_str()), Some("french"));

    h.session.set_reload_hold(ReloadHold::KeycodeTabOrder, true);
    h.run();
    merged_sync(&mut h, ",\"keycodeTabOrder\":[\"basic\"]");
    assert_eq!(prefs(&h).keycode_tab_order, None);
    h.session.set_reload_hold(ReloadHold::KeycodeTabOrder, false);
    h.run();
    assert_eq!(prefs(&h).keycode_tab_order, Some(vec!["basic".into()]));

    // Nothing held back means nothing read again.
    h.on().set_typing_mode(Some(TypingMode::Test));
    h.run();
    merged_sync(&mut h, ",\"keycodeTabOrder\":[\"basic\"]");
    h.files.put(UID, &file(",\"keymapScale\":1.9"));
    h.on().set_typing_mode(None);
    h.run();
    assert_eq!(prefs(&h).keymap_scale, 1.0);
}

#[test]
fn the_queue_of_a_key_runs_in_order_and_survives_a_panic() {
    let queue = KeyQueue::default();
    let order: Arc<Mutex<Vec<u32>>> = Arc::default();
    let (release, held) = mpsc::channel::<()>();
    let push = |n: u32| {
        let order = order.clone();
        move || order.lock().unwrap().push(n)
    };
    let first = {
        let task = push(1);
        queue.submit("a", move || {
            held.recv_timeout(Duration::from_secs(5)).unwrap();
            task();
        })
    };
    let broken = queue.submit("a", || panic!("a write"));
    let second = queue.submit("a", push(2));
    // Another key does not wait.
    queue.submit("b", push(3)).wait().unwrap();
    release.send(()).unwrap();
    first.wait().unwrap();
    assert_eq!(broken.wait(), Err(Closed));
    second.wait().unwrap();
    queue.wait_idle();
    assert_eq!(*order.lock().unwrap(), [3, 1, 2]);
}

#[test]
fn values_this_version_cannot_read_are_kept() {
    let mut h = with_file(",\"viewMode\":\"future\",\"somethingNew\":{\"a\":1}");
    assert_eq!(prefs(&h).view_mode, "editor");
    h.patch("keymapScale", number(1.5)).unwrap();
    let written = h.settings_file(UID);
    assert_eq!(written.get("viewMode"), Some(&text("future")));
    assert_eq!(written.get("somethingNew"), Some(&parse("{\"a\":1}").unwrap()));
    assert_eq!(prefs(&h).keymap_scale, 1.5);
    // A change may not bring such a value in.
    assert_eq!(h.patch("viewMode", text("another")), Err(PatchError::Invalid));
    assert_eq!(h.settings_file(UID).get("viewMode"), Some(&text("future")));
}

#[test]
fn an_analyze_change_is_made_from_the_file_as_it_is_written() {
    let mut h = with_file(",\"analyze\":{\"goalDays\":3}");
    h.files.merge_before_write(&file(",\"analyze\":{\"goalDays\":9}"));
    let change = SettingsChange::Analyze(AnalyzeUpdate::new(|stored| {
        let mut analyze = stored.and_then(Value::as_object).cloned().unwrap_or_default();
        let days = match analyze.get("goalDays") {
            Some(Value::Number(n)) => *n,
            _ => 0.0,
        };
        analyze.insert("goalKeystrokes", Value::Number(days * 100.0));
        Some(Value::Object(analyze))
    }));
    let ticket = h.session.change_settings(UID, change);
    assert_eq!(h.answer(ticket), Ok(()));
    let written = h.settings_file(UID).get("analyze").cloned().unwrap();
    assert_eq!(written, parse("{\"goalDays\":9,\"goalKeystrokes\":900}").unwrap());
}

#[test]
fn a_patch_that_could_not_be_written_goes_with_the_next() {
    let mut h = with_file("");
    h.files.fail_writes(true);
    assert!(h.patch("keymapScale", number(1.5)).is_err());
    h.files.fail_writes(false);
    h.patch("layerPanelOpen", Value::Bool(false)).unwrap();

    let stored = h.files.content(UID).unwrap();
    assert!(stored.contains("\"keymapScale\":1.5"), "{stored}");
    assert!(stored.contains("\"layerPanelOpen\":false"), "{stored}");
}

#[test]
fn a_disconnect_tries_the_changes_still_waiting_once_more() {
    let mut h = with_file("");
    h.files.fail_writes(true);
    assert!(h.patch("keymapScale", number(1.5)).is_err());
    h.files.fail_writes(false);
    h.disconnect();

    let stored = h.files.content(UID).unwrap();
    assert!(stored.contains("\"keymapScale\":1.5"), "{stored}");
}

#[test]
fn a_file_written_in_place_of_a_damaged_one_names_what_was_changed_and_has_no_time() {
    let mut h = Harness::new();
    h.files.put(UID, "{\"_rev\":1,");
    h.connect();
    h.patch("keymapScale", number(1.5)).unwrap();
    h.patch("layerPanelOpen", Value::Bool(false)).unwrap();

    let stored = h.files.content(UID).unwrap();
    let marker = "\"_afterDamage\":{\"fields\":[\"keymapScale\",\"layerPanelOpen\"],\"at\":";
    assert!(stored.contains(marker), "{stored}");
    assert!(!stored.contains("_updatedAt"), "{stored}");
}

/// The marker may hold more than the names and the time, as an import leaves
/// the time of the settings it brought.
#[test]
fn a_patch_keeps_what_else_the_marker_holds() {
    let mut h = Harness::new();
    h.files.put(
        UID,
        &file(r#","_afterDamage":{"fields":["autoAdvance"],"at":"x","base":"2026-01-01T00:00:00.000Z"}"#),
    );
    h.connect();
    h.patch("keymapScale", number(1.5)).unwrap();

    let stored = h.files.content(UID).unwrap();
    assert!(stored.contains(r#""fields":["autoAdvance","keymapScale"]"#), "{stored}");
    assert!(stored.contains(r#""base":"2026-01-01T00:00:00.000Z""#), "{stored}");
}

/// A version that does not know the marker writes a time and keeps it.
#[test]
fn a_marker_beside_a_time_is_dropped() {
    let marker =
        r#","_afterDamage":{"fields":["autoAdvance"],"at":"x"},"_updatedAt":"2026-01-01T00:00:00.000Z""#;
    let mut h = with_file(marker);
    h.patch("keymapScale", number(1.5)).unwrap();

    let stored = h.files.content(UID).unwrap();
    assert!(!stored.contains("_afterDamage"), "{stored}");
    assert!(stored.contains("_updatedAt"), "{stored}");
}

/// A map made without the stored one is added to what a merge that landed
/// between the read and the write has brought.
#[test]
fn a_merge_that_lands_after_a_damaged_file_was_read_keeps_its_maps() {
    let mut h = Harness::new();
    h.files.put(UID, "{\"_rev\":1,");
    h.connect();
    h.files.merge_before_write(&file(",\"viewMatrix\":{\"0,0\":{\"row\":3,\"col\":3}}"));
    h.patch("viewMatrix", parse(r#"{"1,1":{"row":2,"col":1}}"#).unwrap()).unwrap();

    let stored = h.files.content(UID).unwrap();
    assert!(stored.contains("\"0,0\""), "{stored}");
    assert!(stored.contains("\"1,1\""), "{stored}");
}
