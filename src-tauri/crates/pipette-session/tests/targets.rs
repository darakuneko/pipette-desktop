// SPDX-License-Identifier: GPL-2.0-or-later
// What a command lands on: the connection it was made for, a place the
// keyboard has, the step of the history, the names and settings of the right
// keyboard, and what of the matrix is recorded and by whom.

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use common::editing::*;
use common::*;
use indexmap::IndexMap;
use pipette_js_json::{Object, Value, parse};
use pipette_keyboard_data::read_layout::read_layout_file;
use pipette_keycodes::build_keymap_rewrite_table;
use pipette_session::*;
use pipette_typing_test::config::{Mode as TestMode, TypingTestConfig};
use pipette_typing_test::entropy::Entropy;
use pipette_typing_test::host::{Event, HostOptions, HostSetup, Outcome, TypingTestHost};
use pipette_typing_test::key::KeyEvent;
use pipette_typing_test::run_state::{Now, RunStatus};
use pipette_typing_test::words::library::TextLibrary;

const DUMMY: &str = r#"{"name":"Blank","matrix":{"rows":1,"cols":2},"layouts":{"keymap":[["0,0","0,1"]]}}"#;

// --- the connection a command is for ---

#[test]
fn a_command_made_for_another_connection_is_refused() {
    let mut h = Harness::connected();
    let before = h.snap();
    h.disconnect();
    h.connect();
    h.rig.clear_log();
    let old = h.session.on(&before);
    let pick = old.set_keycode(1, key(0, 0), KC_D, None);
    let paste = old.set_keys(layer_one(&[(0, KC_D)]), SetKeysOptions::default());
    let undo = old.undo(None);
    let name = old.set_layer_name(0, "Old".into());
    let lock = old.lock(false);
    let disconnect = old.disconnect();
    old.request_unlock(false);
    old.set_matrix_tester(true);
    assert_eq!(h.answer(pick), Err(EditError::ConnectionChanged));
    assert_eq!(h.answer(paste).unwrap_err().cause, EditError::ConnectionChanged);
    assert_eq!(h.answer(undo).error, Some(EditError::ConnectionChanged));
    assert_eq!(h.answer(name), Err(EditError::ConnectionChanged));
    assert_eq!(h.answer(lock), Err(EditError::ConnectionChanged));
    assert_eq!(h.answer(disconnect), Err(EditError::ConnectionChanged));
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
    assert!(h.snap().unlock.is_none());
    assert!(h.rig.log().iter().all(|r| r[0] != SET_KEYCODE));
    // A file opened afterwards is another connection too.
    let device = h.snap();
    h.disconnect();
    let ticket = h.session.open_dummy(DUMMY.into());
    h.answer(ticket).unwrap();
    let ticket = h.session.on(&device).set_keycode(0, key(0, 0), KC_D, None);
    assert_eq!(h.answer(ticket), Err(EditError::ConnectionChanged));
    assert_eq!(h.key(0, 0, 0), 0);
}

#[test]
fn a_settings_patch_goes_to_the_keyboard_it_names() {
    let mut h = Harness::connected();
    let mut patch = Object::new();
    patch.insert("keymapScale", Value::Number(1.5));
    let ticket = h.session.patch_settings(OTHER_UID, patch);
    assert_eq!(h.answer(ticket), Ok(()));
    assert_eq!(h.settings_file(OTHER_UID).get("keymapScale"), Some(&Value::Number(1.5)));
    assert_eq!(h.snap().settings.as_ref().unwrap().prefs.keymap_scale, 1.0);
    assert!(h.files.content(UID).is_none());
}

// --- places and history ---

#[test]
fn a_place_the_keyboard_does_not_have_is_refused() {
    let mut h = editing();
    for (layer, slot) in [(9, key(0, 0)), (1, key(200, 200)), (1, Slot::Encoder { index: 9, direction: 0 })] {
        let ticket = h.on().set_keycode(layer, slot, KC_D, None);
        assert_eq!(h.answer(ticket), Err(EditError::NoSuchPlace), "{layer} {slot:?}");
        let ticket = h.on().swap_keys(layer, key(0, 1), slot);
        assert_eq!(h.answer(ticket).error, Some(EditError::NoSuchPlace), "{layer} {slot:?}");
    }
    let writes = vec![
        KeyWrite { layer: 1, row: 0, col: 0, keycode: KC_D },
        KeyWrite { layer: 1, row: 7, col: 0, keycode: KC_D },
    ];
    let ticket = h.on().set_keys(writes, SetKeysOptions::default());
    assert_eq!(h.answer(ticket), Err(BulkWriteError { applied: 0, cause: EditError::NoSuchPlace }));
    assert_eq!(row(&h), codes([KC_A, KC_B, KC_C]));
    assert!(h.rig.sent(&[SET_KEYCODE]).is_empty());
    assert_eq!(h.snap().history.undo, None);
}

#[test]
fn an_undo_whose_step_is_gone_fails() {
    let mut h = editing();
    h.set_key(1, 0, 0, KC_D).unwrap();
    let map = IndexMap::from([("KC_D".to_owned(), "a".to_owned()), ("KC_A".to_owned(), "d".to_owned())]);
    let rewrite_table = build_keymap_rewrite_table(&h.keyboard().table, &map).unwrap();
    let ticket = h.on().lock(false);
    h.answer(ticket).unwrap();
    // A reset keycode waits for the unlock, and the rest queues behind it.
    let boot = h.on().set_keycode(1, key(0, 2), QK_BOOT_V6, None);
    let rewrite = h.on().rewrite_keymap(rewrite_table);
    let undo = h.on().undo(None);
    h.run();
    h.finish_unlock();
    assert_eq!(h.answer(boot), Ok(()));
    assert!(!h.answer(rewrite).landed.is_empty());
    assert_eq!(h.answer(undo).error, Some(EditError::HistoryChanged));
    assert_eq!(h.key(1, 0, 2), i64::from(QK_BOOT_V6));
}

// --- names ---

fn with_names(names: &str) -> Harness {
    let mut h = Harness::new();
    h.files.put(
        UID,
        &format!(r#"{{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true,"layerNames":{names}}}"#),
    );
    h.connect();
    h
}

#[test]
fn a_rename_patches_its_layer_alone() {
    let mut h = with_names(r#"["a","b","c","d"]"#);
    // Another machine's change lands between the read and the write.
    h.files.merge_before_write(
        r#"{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true,"layerNames":["a","Theirs","c","d"]}"#,
    );
    let ticket = h.on().set_layer_name(3, "Mine".into());
    h.answer(ticket).unwrap();
    let names = h.settings_file(UID).get("layerNames").cloned().unwrap();
    assert_eq!(names, parse(r#"["a","Theirs","c","Mine"]"#).unwrap());
}

#[test]
fn the_names_of_a_pipette_file_stay_in_the_file() {
    let mut h = with_names(r#"["Mine0","Mine1","Mine2","Mine3"]"#);
    let keyboard = h.keyboard();
    let mut data = keyboard.data.clone();
    data.layer_names = ["Old0", "Old1", "Old2", "Old3"].map(Into::into).to_vec();
    let text = data.serialize(&keyboard.table).to_json_pretty();
    h.disconnect();
    let writes = h.files.writes().len();
    let ticket = h.session.open_file(text.clone(), "f".into(), "f".into());
    h.answer(ticket).unwrap();
    let ticket = h.on().set_layer_name(3, "Edited".into());
    h.answer(ticket).unwrap();
    assert_eq!(h.keyboard().layer_names()[3], "Edited");
    let file = read_layout_file(&text, Some(6), &h.keyboard().table).unwrap();
    let ticket = h.on().apply_file(file);
    h.answer(ticket).unwrap();
    assert_eq!(h.files.writes().len(), writes);
    h.disconnect();
    h.connect();
    assert_eq!(h.keyboard().layer_names(), ["Mine0", "Mine1", "Mine2", "Mine3"]);
}

#[test]
fn closing_a_file_or_a_definition_keeps_the_last_keyboard() {
    let mut h = Harness::connected();
    h.disconnect();
    let last = parse(r#"{"vendorId":9,"productId":9}"#).unwrap();
    h.app.put("lastDevice", last.clone());
    let ticket = h.session.open_dummy(DUMMY.into());
    h.answer(ticket).unwrap();
    h.disconnect();
    assert_eq!(h.app.value("lastDevice"), Some(last));
}

// --- what of the matrix is recorded ---

fn recording() -> Harness {
    let mut h = Harness::connected();
    h.unlock();
    h.set_key(0, 2, 2, KC_A).unwrap();
    h.record(true);
    h.advance(100);
    h.recorder.clear();
    h
}

/// The key events recorded, without the hold times that follow them.
fn presses(h: &Harness) -> Vec<Object> {
    let matrix = Value::from("matrix");
    h.recorder.events().into_iter().filter(|e| e.get("kind") == Some(&matrix)).collect()
}

fn tap(h: &mut Harness) {
    h.rig.controller().press_key(2, 2);
    h.advance(60);
    h.rig.controller().release_key(2, 2);
    h.advance(60);
}

#[test]
fn a_held_key_is_counted_once_through_keymap_edits() {
    let mut h = recording();
    h.rig.controller().press_key(2, 2);
    h.advance(100);
    assert_eq!(h.snap().recording.keystrokes, 1);
    for col in 0..3 {
        h.set_key(1, 0, col, KC_B).unwrap();
        h.advance(40);
    }
    assert_eq!(h.snap().recording.keystrokes, 1);
    h.rig.controller().release_key(2, 2);
    h.advance(60);
    tap(&mut h);
    assert_eq!(h.snap().recording.keystrokes, 2);
}

struct Ids;

impl Entropy for Ids {
    fn random(&mut self) -> f64 {
        0.0
    }

    fn run_id(&mut self) -> String {
        "run-1".into()
    }
}

type Asked = Arc<Mutex<Vec<Outcome>>>;

fn now_at(ms: u64) -> Now {
    Now { monotonic_ms: ms as f64, wall_ms: ms as f64 }
}

/// A test view's run of `config`, started by a first key once `running` is
/// set, with what the session asks of the view.
fn typing_run(config: TypingTestConfig, running: bool) -> (TypingRun, Asked) {
    let now = now_at(START_MS);
    let setup = HostSetup {
        config,
        language: "english".into(),
        library: TextLibrary::new(),
        entropy: Box::new(Ids),
        history: None,
        run_logs: Default::default(),
    };
    let mut host = TypingTestHost::new(setup, now);
    let options = HostOptions { recording_active: true, ..HostOptions::default() };
    drop(host.handle(Event::Options(options), now));
    if running {
        let first = host.state().words[0].to_string_lossy().chars().next().unwrap().to_string();
        let key = KeyEvent {
            key: first,
            code: None,
            ctrl: false,
            alt: false,
            meta: false,
            shift: false,
            repeat: false,
        };
        drop(host.handle(Event::Key(key), now));
        assert_eq!(host.state().status, RunStatus::Running);
    }
    let asked = Asked::default();
    let out = asked.clone();
    let on_outcome = Arc::new(move |outcome| out.lock().unwrap().push(outcome));
    (TypingRun { host: Arc::new(Mutex::new(host)), on_outcome }, asked)
}

#[test]
fn a_typing_test_records_nothing_until_its_view_gives_the_run() {
    let mut h = recording();
    h.on().set_typing_mode(Some(TypingMode::Test));
    h.advance(40);
    h.recorder.clear();
    let before = h.snap().recording.keystrokes;
    tap(&mut h);
    assert!(h.recorder.events().is_empty());
    assert_eq!(h.snap().recording.keystrokes, before);
    assert!(h.snap().matrix.pressed.is_empty());

    // With a running run every press is tagged and left out of the count.
    h.on().set_typing_run(Some(typing_run(TypingTestConfig::default(), true).0));
    h.run();
    tap(&mut h);
    let events = presses(&h);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].get("runId"), Some(&Value::from("run-1")));
    assert!(events[0].get("typingTest").is_some() && events[0].get("keyboard").is_some());
    assert_eq!(h.snap().recording.keystrokes, before);

    // Before the run starts the presses are the recording's.
    h.recorder.clear();
    h.on().set_typing_run(Some(typing_run(TypingTestConfig::default(), false).0));
    h.run();
    tap(&mut h);
    assert_eq!(presses(&h).len(), 1);
    assert!(presses(&h)[0].get("typingTest").is_none());
    assert_eq!(h.snap().recording.keystrokes, before + 1);

    // Leaving the test hands the matrix back to the recording.
    h.on().set_typing_mode(None);
    h.advance(40);
    h.recorder.clear();
    tap(&mut h);
    assert_eq!(presses(&h).len(), 1);
    assert!(presses(&h)[0].get("typingTest").is_none());
}

#[test]
fn what_a_frame_finishes_is_handed_to_the_view() {
    let mut h = recording();
    h.on().set_typing_mode(Some(TypingMode::Test));
    let config = TypingTestConfig::new(TestMode::Time { duration: 15.0 });
    let (run, asked) = typing_run(config, true);
    h.on().set_typing_run(Some(run));
    h.advance(1_000);
    assert!(asked.lock().unwrap().is_empty());
    h.recorder.clear();
    // The time runs out: the next frame ends the run.
    h.advance(20_000);
    let asked = asked.lock().unwrap();
    assert_eq!(asked.iter().filter(|o| o.save_result.is_some()).count(), 1);
    assert!(asked.iter().all(|o| o.events.is_empty() && o.flush_uid.is_none()));
    assert_eq!(h.recorder.flushes(), [UID]);
}

#[test]
fn a_timed_test_that_sleeps_is_over_on_waking() {
    let mut h = recording();
    h.on().set_typing_mode(Some(TypingMode::Test));
    let config = TypingTestConfig::new(TestMode::Time { duration: 15.0 });
    let (run, asked) = typing_run(config, true);
    h.on().set_typing_run(Some(run));
    h.advance(1_000);
    h.clock.advance(3_600_000);
    h.run();
    assert_eq!(asked.lock().unwrap().iter().filter(|o| o.save_result.is_some()).count(), 1);
}

#[test]
fn the_matrix_frames_are_fed_with_their_times() {
    let mut h = Harness::connected();
    h.unlock();
    let frames: Arc<Mutex<Vec<MatrixSample>>> = Arc::default();
    let out = frames.clone();
    let id = h.session.subscribe_matrix(move |f| out.lock().unwrap().push(f.clone()));
    h.on().set_matrix_tester(true);
    h.advance(100);
    h.rig.controller().press_key(2, 2);
    h.advance(40);
    let generation = h.snap().generation;
    {
        let frames = frames.lock().unwrap();
        assert!(frames.len() >= 6, "{}", frames.len());
        assert!(frames.windows(2).all(|w| w[1].at_ms == w[0].at_ms + 20), "{frames:?}");
        assert!(frames.iter().all(|f| f.generation == generation));
        assert!(frames.last().unwrap().pressed.contains(&(2, 2)));
    }
    h.session.unsubscribe(id);
    let count = frames.lock().unwrap().len();
    h.advance(100);
    assert_eq!(frames.lock().unwrap().len(), count);
}

#[test]
fn a_layer_is_given_as_a_dense_array() {
    let h = editing();
    let keyboard = h.keyboard();
    let layer = keyboard.layer_keycodes(1);
    assert_eq!(layer.len(), 70);
    assert_eq!(layer[..3], [KC_A, KC_B, KC_C]);
    for (i, &code) in layer.iter().enumerate() {
        let (r, c) = (u8::try_from(i / 14).unwrap(), u8::try_from(i % 14).unwrap());
        assert_eq!(Some(i64::from(code)), keyboard.keycode(1, r, c));
    }
    assert_eq!(keyboard.layer_keycodes(9), vec![0; 70]);
}

#[test]
fn a_command_that_panics_closes_its_ticket_and_the_session_goes_on() {
    let mut h = Harness::connected();
    let mut once = true;
    h.rig.on_request(move |request| {
        if request[0] == SET_KEYCODE && std::mem::take(&mut once) {
            panic!("a bug under the device");
        }
    });
    let mut ticket = h.on().set_keycode(1, key(0, 0), KC_D, None);
    h.run();
    assert_eq!(ticket.try_take(), Some(Err(Closed)));
    // The connection is dropped with it.
    assert_eq!(h.snap().connection, Connection::Disconnected);
    h.connect();
    assert_eq!(h.set_key(1, 0, 0, KC_D), Ok(()));
}

#[test]
fn a_saved_layout_is_not_applied_to_another_connection() {
    let mut h = Harness::connected();
    let before = h.snap();
    let keyboard = h.keyboard();
    let text = keyboard.data.serialize(&keyboard.table).to_json_pretty();
    let file = read_layout_file(&text, Some(6), &keyboard.table).unwrap();
    h.disconnect();
    h.connect();
    let ticket = h.session.on(&before).apply_file(file);
    assert_eq!(h.answer(ticket), Err(ApplyError::NotStarted(EditError::ConnectionChanged)));
}

#[test]
fn polls_that_see_no_change_publish_nothing() {
    let mut h = recording();
    h.on().set_matrix_tester(true);
    h.run();
    h.rig.clear_log();
    let revision = h.snap().revision;
    h.advance(10_000);
    assert!(h.rig.log().len() >= 500);
    assert_eq!(h.snap().revision, revision);
}

// --- a history entry and what was written past it ---

fn unrecorded(h: &mut Harness, col: u8, keycode: u16) {
    let writes = layer_one(&[(col, keycode)]);
    let ticket = h.on().set_keys(writes, SetKeysOptions { record: false, stop: None });
    assert_eq!(h.answer(ticket), Ok(()));
}

#[test]
fn an_undo_does_not_write_over_a_value_its_entry_did_not_leave() {
    let mut h = editing();
    h.set_key(1, 0, 1, KC_D).unwrap();
    h.set_key(1, 0, 0, KC_D).unwrap();
    unrecorded(&mut h, 0, KC_C);
    h.rig.clear_log();
    let result = undo(&mut h);
    assert_eq!((result.landed.len(), result.error), (0, Some(EditError::HistoryChanged)));
    assert!(h.rig.sent(&[SET_KEYCODE]).is_empty());
    assert_eq!(row(&h), codes([KC_C, KC_D, KC_C]));
    // The entry is dropped and the one under it still applies.
    assert_eq!(undo(&mut h).error, None);
    assert_eq!(row(&h), codes([KC_C, KC_B, KC_C]));
    // The same for a redo.
    unrecorded(&mut h, 1, KC_A);
    assert_eq!(redo(&mut h).error, Some(EditError::HistoryChanged));
    assert_eq!(row(&h), codes([KC_C, KC_A, KC_C]));
    assert_eq!(h.snap().history.redo, None);
}

#[test]
fn a_batch_is_applied_only_when_every_place_holds_its_value() {
    let mut h = editing();
    // One place twice in a paste: its values chain.
    set_keys(&mut h, layer_one(&[(0, KC_D), (1, KC_D), (0, KC_B)])).unwrap();
    assert_eq!(undo(&mut h).error, None);
    assert_eq!(row(&h), codes([KC_A, KC_B, KC_C]));
    assert_eq!(redo(&mut h).error, None);
    assert_eq!(row(&h), codes([KC_B, KC_D, KC_C]));
    unrecorded(&mut h, 1, KC_C);
    h.rig.clear_log();
    assert_eq!(undo(&mut h).error, Some(EditError::HistoryChanged));
    assert!(h.rig.sent(&[SET_KEYCODE]).is_empty());
    assert_eq!(h.snap().history.undo, None);
}

#[test]
fn an_undo_that_cannot_apply_asks_for_no_unlock() {
    let mut h = editing();
    h.set_key(1, 0, 0, QK_BOOT_V6).unwrap();
    h.set_key(1, 0, 0, KC_D).unwrap();
    unrecorded(&mut h, 0, KC_C);
    let ticket = h.on().lock(false);
    h.answer(ticket).unwrap();
    let ticket = h.on().undo(None);
    assert_eq!(h.answer(ticket).error, Some(EditError::HistoryChanged));
    assert!(h.snap().unlock.is_none());
}

// --- a stopped bulk write ---

#[test]
fn a_bulk_write_stopped_already_asks_for_no_unlock() {
    let mut h = Harness::connected();
    let stop = Arc::new(AtomicBool::new(true));
    let writes = layer_one(&[(0, QK_BOOT_V6)]);
    let ticket = h.on().set_keys(writes, SetKeysOptions { record: true, stop: Some(stop) });
    assert_eq!(h.answer(ticket), Err(BulkWriteError { applied: 0, cause: EditError::Stopped }));
    assert!(h.snap().unlock.is_none());
    // Nor does one stopped while it waits behind a sequence left open.
    h.on().request_unlock(false);
    h.run();
    h.on().cancel_unlock();
    let stop = Arc::new(AtomicBool::new(true));
    let writes = layer_one(&[(0, KC_D)]);
    let ticket = h.on().set_keys(writes, SetKeysOptions { record: true, stop: Some(stop) });
    assert_eq!(h.answer(ticket), Err(BulkWriteError { applied: 0, cause: EditError::Stopped }));
    assert!(h.snap().unlock.is_none());
}
