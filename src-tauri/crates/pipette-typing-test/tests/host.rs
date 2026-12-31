// SPDX-License-Identifier: GPL-2.0-or-later
//! What the host does around a run: what is recorded and saved, and for
//! whom.

mod common;
#[path = "common/rig.rs"]
mod rig;

use common::*;
use pipette_js_json::Value;
use pipette_typing_test::config::{Mode, TypingTestConfig};
use pipette_typing_test::host::{Event, HostOptions};
use pipette_typing_test::key::KeyEvent;
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::run_state::RunStatus;
use pipette_typing_test::typing_test::Load;
use pipette_typing_test::view_model::LineSnapshot;
use pipette_typing_test::words::library::TextLibrary;
use rig::*;

// --- what is kept of the keystrokes ---

#[test]
fn without_consent_no_log_is_kept() {
    let mut rig = Rig::text("one two");
    rig.send(Event::Options(HostOptions { consent_accepted: false, ..options() }));
    rig.finish();
    assert_eq!(rig.done.results.len(), 1);
    assert!(rig.done.logs.is_empty());
}

#[test]
fn consent_taken_back_drops_what_was_buffered() {
    let mut rig = Rig::text("one two six");
    rig.type_correctly(4);
    rig.send(Event::Options(HostOptions { consent_accepted: false, ..options() }));
    rig.send(Event::Options(options()));
    rig.finish();
    assert!(rig.logged().iter().all(|&(word, _)| word > 0), "nothing of the first word");
    assert!(!rig.logged().is_empty());
}

#[test]
fn another_keyboard_drops_what_was_buffered() {
    let mut rig = Rig::text("one two six");
    rig.type_correctly(4);
    let keycodes = rig.keycodes.clone();
    rig.send(Event::Keyboard(Some((keyboard("other"), keycodes))));
    rig.finish();
    assert_eq!(rig.done.logs[0].0, "other");
    assert!(rig.logged().iter().all(|&(word, _)| word > 0), "nothing of the first keyboard");
}

#[test]
fn a_view_only_run_is_not_saved_or_tagged() {
    let mut rig = Rig::text("one two");
    rig.send(Event::Options(HostOptions { view_only: true, recording_active: true, ..options() }));
    rig.finish();
    assert!(rig.done.results.is_empty() && rig.done.logs.is_empty());
    assert!(rig.host.finished_result().is_none());
    assert!(!rig.done.events.is_empty(), "the REC toggle records the keys");
    assert!(rig.done.events.iter().all(|e| *get(e, "typingTest") == Value::Null));
}

#[test]
fn a_run_the_user_never_started_takes_no_press_before_its_first_key() {
    let logged_first_press = |restarted: bool| {
        let mut library = TextLibrary::new();
        library.insert_file_import(library.read_ticket(), "t", &text_record("on", false));
        let config = TypingTestConfig::new(Mode::FileImport { text_id: "t".into() });
        let mut rig = Rig::new(config, library, Vec::new());
        if restarted {
            rig.send(Event::Restart { countdown: false });
        }
        // The poll sees the press as the window gets the key, and first.
        rig.frame(&['o']);
        rig.key('o');
        rig.advance(10.0);
        rig.frame(&[]);
        rig.advance(10.0);
        rig.stroke('n');
        rig.logged().len()
    };
    // The press of the key that ends the run is seen after it, in both.
    assert_eq!(logged_first_press(true), 1);
    assert_eq!(logged_first_press(false), 0);
}

#[test]
fn the_views_lines_count_only_for_their_own_run() {
    let line_breaks = |of_this_run: bool, word_count: usize| {
        let mut rig =
            Rig::new(TypingTestConfig::new(Mode::Words { word_count: 4.0 }), TextLibrary::new(), Vec::new());
        rig.send(Event::Restart { countdown: false });
        let state = rig.host.state();
        let run_id = if of_this_run { state.run_id.clone() } else { "before".to_owned() };
        let lines = Some(vec![vec![0, 1], vec![2, 3]]);
        rig.send(Event::Lines(Some(LineSnapshot { run_id, word_count, lines })));
        rig.finish();
        rig.done.logs[0].1.line_breaks.clone()
    };
    assert_eq!(line_breaks(true, 4), Some(vec![1]));
    assert_eq!(line_breaks(false, 4), None);
    // Lines measured before the run had all its words.
    assert_eq!(line_breaks(true, 3), None);
}

#[test]
fn a_dead_or_unnamed_key_is_no_keystroke() {
    let mut rig = Rig::text("one");
    for key in ["Dead", "Unidentified"] {
        rig.send(Event::Key(KeyEvent::new(key)));
    }
    assert_eq!(rig.host.state().status, RunStatus::Waiting);
    assert_eq!(rig.host.state().total_keystrokes, 0.0);
}

#[test]
fn a_late_countdown_timer_does_not_stop_a_run() {
    let mut rig = Rig::text("one two");
    rig.key('o');
    rig.send(Event::CountdownDone);
    assert_eq!(rig.host.state().status, RunStatus::Running);
}

// --- results ---

#[test]
fn every_finished_run_is_saved_once() {
    let mut rig = Rig::text("one");
    for _ in 0..3 {
        rig.send(Event::Restart { countdown: false });
        rig.finish();
        rig.send(Event::Tick);
        rig.send(Event::Focus(false));
        rig.send(Event::Focus(true));
    }
    let ids: Vec<_> = rig.done.results.iter().map(|r| r.run_id().map(str::to_owned)).collect();
    assert_eq!(ids.len(), 3, "{ids:?}");
    assert!(ids.windows(2).all(|w| w[0] != w[1]));
    assert_eq!(rig.done.logs.len(), 3);
}

#[test]
fn a_name_goes_to_the_finished_run_whatever_the_history_says() {
    let mut rig = Rig::text("one");
    rig.finish();
    let older = rig.done.results[0].clone();
    rig.send(Event::History(Some(vec![older.clone()])));
    rig.advance(60_000.0);
    rig.send(Event::Restart { countdown: false });
    rig.finish();
    // The history has not been read again: its newest is the older run.
    rig.send(Event::Name("mine".into()));
    let newer = rig.done.results[1].date().to_owned();
    assert_ne!(newer, older.date());
    assert_eq!(rig.done.renames, [(newer.clone(), "mine".to_owned())]);
    assert_eq!(rig.host.finished_result().map(|r| r.date().to_owned()), Some(newer));
}

// --- paused runs ---

fn memory() -> TypingTestMemory {
    let mut rig = Rig::text("one two");
    rig.type_correctly(4);
    let outcome = rig.host.handle(Event::Pause, rig.clocks());
    outcome.save_memory.expect("a paused test")
}

#[test]
fn a_restore_that_was_replaced_is_not_a_lost_text() {
    let config = TypingTestConfig::new(Mode::Words { word_count: 3.0 });
    let mut rig = Rig::new(config.clone(), TextLibrary::new(), Vec::new());
    let Load::Needs(pending) = rig.send(Event::Restore { memory: memory(), resume: true }) else {
        panic!("the text is not loaded");
    };
    rig.send(Event::SetConfig(config));
    assert!(matches!(rig.send(Event::Loaded(pending.clone())), Load::Superseded));
    assert!(matches!(rig.send(Event::LoadFailed(pending)), Load::Superseded));

    // Nothing put in the library: the text is gone.
    let Load::Needs(pending) = rig.send(Event::Restore { memory: memory(), resume: true }) else {
        panic!("the text is not loaded");
    };
    assert!(matches!(rig.send(Event::Loaded(pending)), Load::Failed));
}

#[test]
fn a_text_read_before_a_sync_is_read_again() {
    let mut rig = Rig::new(TypingTestConfig::default(), TextLibrary::new(), Vec::new());
    let Load::Needs(pending) = rig.send(Event::Restore { memory: memory(), resume: true }) else {
        panic!("the text is not loaded");
    };
    rig.host.library_mut().revalidate_file_imports(Some(&[]));
    let old = text_record("old text", false);
    assert!(!rig.host.library_mut().insert_file_import(pending.ticket, "t", &old));
    assert!(rig.host.library().file_import("t").is_none());

    let Load::Needs(again) = rig.send(Event::Loaded(pending)) else { panic!("asked again") };
    let record = text_record("one two", false);
    assert!(rig.host.library_mut().insert_file_import(again.ticket, "t", &record));
    assert!(matches!(rig.send(Event::Loaded(again)), Load::Done));
    assert_eq!(rig.host.state().status, RunStatus::Running);
}

#[test]
fn pausing_keeps_the_test_and_drops_its_log() {
    let mut rig = Rig::text("one two");
    rig.type_correctly(4);
    let outcome = rig.host.handle(Event::Pause, rig.clocks());
    let memory = outcome.save_memory.clone().expect("a paused test");
    rig.keep(outcome);
    assert_eq!(rig.host.state().status, RunStatus::Paused);
    rig.advance(60_000.0);
    rig.send(Event::Restore { memory, resume: true });
    rig.finish();
    assert_eq!(rig.done.results[0].run_id(), Some("run-2"), "the run keeps its id");
    assert!(rig.done.logs.is_empty(), "a log with a pause in it is not saved");
}

#[test]
fn a_half_typed_word_and_its_waiting_n_come_back() {
    let mut rig =
        Rig::text_with("ほん かわ", true, TypingTestConfig::new(Mode::FileImport { text_id: "t".into() }));
    for c in "hon".chars() {
        rig.stroke(c);
    }
    let outcome = rig.host.handle(Event::Pause, rig.clocks());
    let memory = outcome.save_memory.clone().expect("a paused test");
    rig.keep(outcome);
    rig.send(Event::Restart { countdown: false });
    rig.send(Event::Restore { memory, resume: true });
    rig.key('k');
    let state = rig.host.state();
    assert_eq!(state.current_word_index, 1);
    assert_eq!(state.romaji_keystrokes.as_str(), Some("k"));
}

#[test]
fn a_resumed_text_keeps_its_japanese_input_choices() {
    let json = r#"{"mode":"fileImport","textId":"t","romajiInput":true,
        "romaji":{"inputMethod":"kana","lineEndEnter":false,"disabledStyles":["kunrei"]}}"#;
    let config = pipette_js_json::parse(json).ok().and_then(|v| TypingTestConfig::from_value(&v));
    let config = config.expect("a config");
    let mut rig = Rig::text_with("ほん かわ", true, config.clone());
    rig.stroke('ほ');
    let outcome = rig.host.handle(Event::Pause, rig.clocks());
    let memory = outcome.save_memory.clone().expect("a paused test");
    rig.keep(outcome);
    rig.send(Event::Restore { memory: memory.clone(), resume: true });
    assert_eq!(rig.host.config(), &config);

    // Resumed while another config is in force: the choices are carried.
    let words = TypingTestConfig { romaji: config.romaji.clone(), ..TypingTestConfig::default() };
    rig.send(Event::SetConfig(words));
    rig.send(Event::Restore { memory, resume: true });
    assert_eq!(rig.host.config().romaji, config.romaji);
    assert_eq!(rig.host.config().mode, Mode::FileImport { text_id: "t".into() });
}
