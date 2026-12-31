// SPDX-License-Identifier: GPL-2.0-or-later
//! Joining characters to presses, the clocks, input methods and long runs
//! with Weak Spot Training.

mod common;
#[path = "common/rig.rs"]
mod rig;

use std::sync::Arc;

use common::*;
use pipette_js_json::{Object, Value, parse};
use pipette_typing_test::config::{
    InputMethod, Mode, RomajiDetailSettings, RomajiStyle, TypingTestConfig, WeakSpotDetailSettings,
};
use pipette_typing_test::expected_char::derive_expected_char;
use pipette_typing_test::host::{Event, HostOptions};
use pipette_typing_test::key::KeyEvent;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_state::RunStatus;
use pipette_typing_test::words::library::TextLibrary;
use rig::*;

// --- characters and presses ---

#[test]
fn a_missed_press_disturbs_only_itself() {
    let mut rig = Rig::text(&words(200));
    rig.type_correctly(12);
    // The key goes down and up between two polls.
    rig.key(rig.next());
    rig.advance(100.0);
    rig.finish();
    assert_eq!(rig.joined_to_another_key(), 0);
    assert_eq!(rig.not_right(), 0);
    assert!(rig.logged().len() > 1000);
}

#[test]
fn a_press_whose_character_never_comes_disturbs_only_itself() {
    let mut rig = Rig::text(&words(200));
    rig.type_correctly(12);
    // A key the window does not get, such as one the desktop takes.
    rig.frame(&['q']);
    rig.advance(40.0);
    rig.frame(&[]);
    rig.advance(100.0);
    rig.finish();
    // That press alone stays without a character of its own.
    assert_eq!(rig.joined_to_another_key(), 1);
    assert_eq!(rig.not_right(), 1);
}

#[test]
fn a_held_backspace_disturbs_nothing_that_follows() {
    let mut rig = Rig::text(&words(200));
    rig.type_correctly(12);
    for _ in 0..6 {
        rig.stroke('z');
    }
    rig.key('\u{8}');
    rig.advance(10.0);
    rig.frame(&['\u{8}']);
    for _ in 0..5 {
        rig.advance(30.0);
        rig.key_as('\u{8}', true);
    }
    rig.advance(20.0);
    rig.frame(&[]);
    // The next key follows the last repeat at once.
    rig.finish();
    assert_eq!(rig.joined_to_another_key(), 0);
    // The three wrong keys inside the word; past it nothing is expected.
    assert_eq!(rig.not_right(), 3);
}

#[test]
fn a_character_sent_at_the_release_still_finds_its_press() {
    let mut rig = Rig::text("one two six");
    // Auto Shift: the character comes when the key is let go.
    for _ in 0..8 {
        let c = rig.next();
        rig.frame(&[c]);
        rig.advance(150.0);
        rig.key(c);
        rig.advance(10.0);
        rig.frame(&[]);
        rig.advance(40.0);
    }
    rig.finish();
    assert_eq!(rig.joined_to_another_key(), 0);
    assert_eq!(rig.not_right(), 0);
}

#[test]
fn a_tap_hold_key_and_the_keys_rolled_after_it_find_their_characters() {
    let mut rig = Rig::text("on on on");
    rig.set_keycode('o', "LSFT_T(KC_O)");
    for n_comes_up_first in [false, true] {
        // The next key goes down before the tap-hold one comes up, and the
        // keyboard sends both at that release, which the window hears of a
        // little after the poll did.
        rig.frame(&['o']);
        rig.advance(70.0);
        rig.frame(&['o', 'n']);
        rig.advance(30.0);
        if n_comes_up_first {
            rig.frame(&['o']);
        }
        rig.advance(40.0);
        rig.frame(&[]);
        rig.advance(45.0);
        rig.key('o');
        rig.key('n');
        rig.advance(100.0);
        rig.stroke(' ');
    }
    rig.finish();
    assert_eq!(rig.joined_to_another_key(), 0);
    assert_eq!(rig.not_right(), 0);
}

// --- what a settings file asks for ---

#[test]
fn a_damaged_settings_file_cannot_ask_for_endless_words() {
    let read = |json: &str| {
        let value = parse(json).expect("json");
        TypingTestConfig::from_value(&value).expect("a config").mode
    };
    let words = |count| Mode::Words { word_count: count };
    assert_eq!(read(r#"{"mode":"words","wordCount":1e18}"#), words(10_000.0));
    assert_eq!(read(r#"{"mode":"words","wordCount":-5}"#), words(0.0));
    let Mode::Tatoeba { line_count, .. } = read(r#"{"mode":"tatoeba","lineCount":1e18}"#) else {
        panic!("tatoeba");
    };
    assert_eq!(line_count, 1000.0);
}

// --- clocks ---

#[test]
fn a_wall_clock_set_back_does_not_touch_the_time_of_the_run() {
    let mut rig = Rig::text(&words(10));
    rig.type_correctly(8);
    rig.wall_offset -= 3_600_000.0;
    rig.finish();
    let result = &rig.done.results[0];
    let state = rig.host.state();
    let elapsed = state.end_time.zip(state.start_time).map(|(end, start)| end - start).expect("ran");
    assert!(elapsed > 0.0 && elapsed < 10_000.0, "{elapsed}");
    assert!(number(get(&result.to_value(), "wpm")) > 0.0);
    // Its log no longer matches the wall clock.
    assert!(state.gapped && rig.done.logs.is_empty());
    // Dates follow the wall clock.
    assert!(result.date().starts_with("2025-06-15T14"), "{}", result.date());
    let last = rig.done.events.last().expect("events");
    let ts = number(get(last, "ts"));
    assert!((ts - rig.clocks().wall_ms).abs() < 1000.0, "{ts}");
}

#[test]
fn a_gap_is_left_out_of_a_run_without_a_time_limit() {
    for first_after_sleep in ["tick", "key"] {
        let mut rig = Rig::text(&words(10));
        rig.type_correctly(8);
        rig.advance(600_000.0);
        if first_after_sleep == "tick" {
            rig.send(Event::Tick);
        }
        rig.finish();
        let state = rig.host.state();
        let elapsed = state.end_time.zip(state.start_time).map(|(end, start)| end - start).expect("ran");
        assert!(elapsed < 10_000.0, "{first_after_sleep}: {elapsed}");
        assert!(state.gapped && rig.done.logs.is_empty());
        assert_eq!(rig.done.results.len(), 1);
    }
}

#[test]
fn a_shorter_gap_is_typing_time() {
    let mut rig = Rig::text(&words(10));
    rig.type_correctly(8);
    rig.advance(4_800.0);
    rig.finish();
    let state = rig.host.state();
    let elapsed = state.end_time.zip(state.start_time).map(|(end, start)| end - start).expect("ran");
    assert!(elapsed > 4_800.0 && !state.gapped, "{elapsed}");
    assert_eq!(rig.done.logs.len(), 1);
}

#[test]
fn characters_outside_the_bmp_are_deleted_and_counted_whole() {
    let rig = Rig::text("a😀b c");
    let mut state = rig.host.state().clone();
    state.handle_char(&"a😂".into());
    state.handle_backspace();
    assert_eq!(state.current_input.as_str(), Some("a"));
    let tally = |state: &pipette_typing_test::run_state::TypingTestState| {
        state.mistakes.iter().map(|(k, v)| (k.to_string_lossy().into_owned(), number(v))).collect::<Vec<_>>()
    };
    assert_eq!(tally(&state), [("😀".to_owned(), 1.0)]);

    // A correct letter after an emoji typed as something narrower is no miss.
    let mut state = rig.host.state().clone();
    state.handle_char(&"axb".into());
    state.handle_backspace();
    assert!(state.mistakes.is_empty());
}

#[test]
fn a_timed_run_that_slept_ends_when_its_time_ran_out() {
    for first_after_sleep in ["tick", "key"] {
        let config = TypingTestConfig::new(Mode::Time { duration: 15.0 });
        let mut rig = Rig::new(config, TextLibrary::new(), Vec::new());
        rig.send(Event::Restart { countdown: false });
        rig.type_correctly(10);
        let start = rig.host.state().start_time.expect("started");
        let typed = rig.host.state().total_keystrokes;
        rig.advance(3_600_000.0);
        assert_eq!(rig.host.metrics(rig.now).elapsed_seconds, 15.0);
        match first_after_sleep {
            "tick" => {
                rig.send(Event::Tick);
            }
            _ => rig.key(rig.next()),
        }
        assert_eq!(rig.host.state().status, RunStatus::Finished);
        assert_eq!(rig.host.state().end_time, Some(start + 15_000.0));
        assert_eq!(rig.host.state().total_keystrokes, typed);
        assert_eq!(number(get(&rig.done.results[0].to_value(), "durationSeconds")), 15.0);
        assert_eq!(rig.done.logs[0].1.duration_ms, 15_000.0);
        assert!(rig.host.state().wpm_history.iter().all(|&wpm| wpm > 0.0));
    }
}

// --- input methods ---

fn kana_config() -> TypingTestConfig {
    let mut config = TypingTestConfig::new(Mode::FileImport { text_id: "t".into() });
    config.romaji =
        Some(RomajiDetailSettings { input_method: Some(InputMethod::Kana), ..Default::default() });
    config
}

#[test]
fn kana_input_ignores_what_an_input_method_commits() {
    let mut rig = Rig::text_with("かきくけこ", true, kana_config());
    rig.send(Event::CompositionStart);
    rig.send(Event::CompositionUpdate("かき".into()));
    rig.send(Event::CompositionEnd("かきくけこ".into()));
    let state = rig.host.state();
    assert_eq!(state.status, RunStatus::Waiting);
    assert!(state.current_input.is_empty() && state.composition_text.is_empty());
}

#[test]
fn option_types_a_character_where_it_is_said_to() {
    // Ctrl and Alt are AltGr only where Option types nothing.
    for (option_types_characters, altgr) in [(true, "a"), (false, "a@")] {
        let mut rig = Rig::text("a@b");
        rig.send(Event::Options(HostOptions { option_types_characters, ..options() }));
        rig.key('a');
        rig.send(Event::Key(KeyEvent { ctrl: true, alt: true, ..KeyEvent::new("@") }));
        assert_eq!(rig.host.state().current_input.as_str(), Some(altgr));
    }
    for (option_types_characters, typed) in [(true, "a@"), (false, "a")] {
        let mut rig = Rig::text("a@b");
        rig.send(Event::Options(HostOptions { option_types_characters, ..options() }));
        rig.key('a');
        rig.send(Event::Key(KeyEvent { alt: true, ..KeyEvent::new("@") }));
        assert_eq!(rig.host.state().current_input.as_str(), Some(typed));
        // A shortcut is not.
        rig.send(Event::Key(KeyEvent { alt: true, ..KeyEvent::new("Backspace") }));
        assert_eq!(rig.host.state().current_input.as_str(), Some(typed));
    }
}

#[test]
fn the_guides_of_one_run_share_their_words() {
    let mut config = TypingTestConfig::new(Mode::FileImport { text_id: "t".into() });
    let mut rig = Rig::text_with("かき くけ", true, config.clone());
    let first = rig.host.romaji_guide().expect("guide").words;
    rig.key('k');
    let second = rig.host.romaji_guide().expect("guide").words;
    assert!(Arc::ptr_eq(&first, &second));

    config.romaji = kana_config().romaji;
    let mut rig = Rig::text_with("かき くけ", true, config);
    let first = rig.host.kana_guide().expect("guide").words;
    assert!(Arc::ptr_eq(&first, &rig.host.kana_guide().expect("guide").words));
}

// --- long runs ---

fn missed_z() -> TypingTestResult {
    let result = r#"{"date":"2025-06-01T00:00:00.000Z","wpm":1,"accuracy":1,"wordCount":1,
        "correctChars":1,"incorrectChars":1,"durationSeconds":1,"mode":"time","language":"english",
        "mistakes":{"z":100}}"#;
    TypingTestResult::from_value(&parse(result).expect("json")).expect("result")
}

/// A timed run of `seconds` over `list`, typed until it was refilled a few
/// times.
fn long_run(list: &[&str], seconds: f64, training: bool) -> Rig {
    let words = Value::Array(list.iter().map(|&w| Value::from(w)).collect());
    let mut library = TextLibrary::new();
    library.insert_language("english", &Value::Object([("words", words)].into_iter().collect::<Object>()));
    let mut config = TypingTestConfig::new(Mode::Time { duration: seconds });
    config.weak_spot_training_mode = Some(training);
    config.weak_spot = training.then(WeakSpotDetailSettings::default);
    let mut rig = Rig::new(config, library, vec![missed_z()]);
    rig.send(Event::Restart { countdown: false });
    while rig.host.state().current_word_index < 320 {
        rig.key(rig.next());
        rig.advance(1.0);
    }
    rig
}

#[test]
fn refills_keep_the_training_of_the_run() {
    let list = ["ab", "cd", "ef", "gh", "ij", "kl", "mn", "op", "qr", "st", "uv", "wx", "yz"];
    let share = |rig: &Rig| {
        let refilled = &rig.host.state().words[60..];
        let weak = refilled.iter().filter(|w| w.as_str() == Some("yz")).count();
        weak as f64 / refilled.len() as f64
    };
    assert!(share(&long_run(&list, 600.0, true)) > 0.3);
    assert!(share(&long_run(&list, 600.0, false)) < 0.2);
}

#[test]
fn a_refill_does_not_repeat_the_word_before_it() {
    let rig = long_run(&["ab", "cd"], 600.0, false);
    let words = &rig.host.state().words;
    assert!(words.len() > 300, "refilled several times");
    assert!(words.windows(2).all(|w| w[0] != w[1]));
}

#[test]
fn the_wpm_samples_stop_at_their_limit() {
    let mut rig = long_run(&["ab", "cd"], 600.0, true);
    for _ in 0..350 {
        rig.advance(1000.0);
        rig.send(Event::Tick);
    }
    assert_eq!(rig.host.state().wpm_history.len(), 300);
}

// --- mistakes while ん waits ---

/// The mistakes and the logged mistake keys of ほん and `next`, typed as
/// `keys` with a press for each.
fn mistakes_of(next: &str, keys: &str) -> (Vec<(String, f64)>, Vec<String>) {
    let mut config = TypingTestConfig::new(Mode::FileImport { text_id: "t".into() });
    config.romaji = Some(RomajiDetailSettings::default());
    let mut rig = Rig::text_with(&format!("ほん {next}"), true, config);
    for c in keys.chars() {
        rig.stroke(c);
    }
    rig.send(Event::Tick);
    let state = rig.host.state();
    let tally = state.mistakes.iter().map(|(k, v)| (k.to_string_lossy().into_owned(), number(v))).collect();
    let logged = rig.done.logs.last().map_or_else(Vec::new, |_| {
        rig.logged()
            .iter()
            .filter_map(|(_, k)| k.mistake_key.as_ref())
            .map(|k| k.to_string_lossy().into_owned())
            .collect()
    });
    (tally, logged)
}

#[test]
fn a_mistake_goes_to_the_kana_that_was_expected() {
    let tally = |key: &str| vec![(key.to_owned(), 1.0)];
    // Before the n: ん.
    assert_eq!(mistakes_of("かわ", "hoqnkawa").0, tally("n"));
    // While ん waits for かわ: か, also when a second n follows.
    for keys in ["honqkawa", "honqnkawa", "honqzqkawa"] {
        let (mistakes, logged) = mistakes_of("かわ", keys);
        assert_eq!(mistakes, tally("ka"), "{keys}");
        assert!(logged.iter().all(|k| k == "ka"), "{keys}: {logged:?}");
    }
    // あめ cannot confirm a single n, so it is still ん that is expected.
    assert_eq!(mistakes_of("あめ", "honqname").0, tally("n"));
}

/// The run of an imported kana text judged by romaji keys, after `keys`.
fn romaji_run(text: &str, guide_styles: &[&str], keys: &str) -> Rig {
    let mut config = TypingTestConfig::new(Mode::FileImport { text_id: "t".into() });
    let styles = guide_styles.iter().filter_map(|s| RomajiStyle::parse(s)).collect();
    config.romaji = Some(RomajiDetailSettings { guide_styles: Some(styles), ..Default::default() });
    let mut rig = Rig::text_with(text, true, config);
    for c in keys.chars() {
        rig.stroke(c);
    }
    rig
}

/// What the run asks of the key `key`.
fn expected(rig: &Rig, key: &str) -> Option<String> {
    let (state, config) = (rig.host.state(), rig.host.config());
    derive_expected_char(state, config, rig.host.language(), Some(key))
        .map(|c| c.to_string_lossy().into_owned())
}

#[test]
fn the_guide_spells_the_first_of_two_n_with_two_keys() {
    let mut rig = romaji_run("あんんか", &[], "");
    assert_eq!(rig.host.romaji_guide().expect("guide").remaining.as_str(), Some("annnka"));
    let mut rig = romaji_run("あんんか", &[], "an");
    assert_eq!(expected(&rig, "n").as_deref(), Some("n"));
    assert_eq!(rig.host.romaji_guide().expect("guide").remaining.as_str(), Some("nnka"));
    let rig = romaji_run("あんんか", &[], "ajnnnka");
    let tally = rig.host.state().mistakes.iter().map(|(k, _)| k.to_string_lossy().into_owned());
    assert_eq!(tally.collect::<Vec<_>>(), ["n"]);
}

#[test]
fn a_key_taken_while_an_n_waits_is_expected() {
    let rig = romaji_run("んんか", &["xn"], "n");
    assert_eq!(expected(&rig, "x").as_deref(), Some("x"));
    assert_eq!(expected(&rig, "q").as_deref(), Some("n"));
    let rig = romaji_run("んんか", &["xn"], "nxnka");
    assert_eq!(rig.host.state().status, RunStatus::Finished);
    assert_eq!(rig.host.state().incorrect_chars, 0.0);
}
