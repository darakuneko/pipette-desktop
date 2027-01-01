// SPDX-License-Identifier: GPL-2.0-or-later
//! Dead keys in the typing test, with the events Windows and macOS give and
//! a platform answering in the test's words.

mod typing_support;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::{EntityInputHandler as _, Keystroke, Modifiers, TestAppContext, VisualTestContext};
use pipette_typing_test::run_state::RunStatus;
use pipette_ui::typing_test::Dead;
use typing_support::screen::{Fixture, open_with, setup};

const WORDS: &str = r#"{"mode":"words","wordCount":15}"#;

/// What the fake platform says of the next key, and how often it was asked.
#[derive(Clone, Default)]
struct Platform {
    next: Rc<RefCell<Option<Dead>>>,
    asked: Rc<Cell<usize>>,
}

impl Platform {
    fn join(&self, cx: &mut TestAppContext, fixture: &Fixture) {
        let platform = self.clone();
        fixture.screen.update(cx, |screen, _| {
            screen.set_dead_keys(Box::new(move || {
                platform.asked.set(platform.asked.get() + 1);
                platform.next.borrow_mut().take()
            }));
        });
    }

    /// The next key is a dead key held by the app, as on Windows; what it
    /// makes with the key after it is `composed`.
    fn holds(&self, accent: &str, composed: Option<&str>) {
        let composed = composed.map(str::to_owned);
        let compose = Box::new(move || composed.clone());
        *self.next.borrow_mut() = Some(Dead::Held { accent: accent.to_owned(), compose });
    }

    /// The next key is a dead key the system composes, as on macOS.
    fn leaves(&self) {
        *self.next.borrow_mut() = Some(Dead::System);
    }
}

fn start(cx: &mut TestAppContext, words: &str) -> (Fixture, Platform) {
    let fixture = open_with(cx, setup(WORDS, "t", words), false);
    let platform = Platform::default();
    platform.join(cx, &fixture);
    (fixture, platform)
}

fn stroke(key: &str, typed: Option<&str>, modifiers: Modifiers) -> Keystroke {
    Keystroke { modifiers, key: key.into(), key_char: typed.map(Into::into) }
}

/// One key press; whether the test took it.
fn press(cx: &mut TestAppContext, fixture: &Fixture, keystroke: Keystroke) -> bool {
    let mut taken = false;
    fixture.ime(cx, |screen, _, cx| {
        taken = screen.take_key(&keystroke, keystroke.modifiers, None, false, cx);
    });
    taken
}

fn typed(cx: &mut TestAppContext, fixture: &Fixture, key: &str) {
    assert!(press(cx, fixture, stroke(key, Some(key), Modifiers::default())));
}

fn input(cx: &mut TestAppContext, fixture: &Fixture) -> String {
    fixture.input(cx).1
}

fn composing(cx: &mut TestAppContext, fixture: &Fixture) -> String {
    fixture.read(cx, |host| host.state().composition_text.to_string_lossy().into_owned())
}

/// What the run counts: keystrokes, whether they are still a measure, and the
/// right and wrong characters.
fn counted(cx: &mut TestAppContext, fixture: &Fixture) -> (f64, bool, f64, f64) {
    fixture.read(cx, |host| {
        let state = host.state();
        let kspc = state.kspc_uncomputable;
        (state.total_keystrokes, kspc, state.correct_chars, state.incorrect_chars)
    })
}

/// The word `áb` typed as X11 reports a dead key, and finished.
fn typed_on_linux(cx: &mut TestAppContext) -> (f64, bool, f64, f64) {
    let fixture = open_with(cx, setup(WORDS, "t", r#""áb""#), false);
    fixture.ime(cx, |screen, window, cx| {
        screen.replace_and_mark_text_in_range(None, "´", None, window, cx);
        screen.take_key(
            &stroke("dead_acute", None, Modifiers::default()),
            Modifiers::default(),
            Some(34),
            false,
            cx,
        );
    });
    typed(cx, &fixture, "á");
    typed(cx, &fixture, "x");
    assert!(press(cx, &fixture, stroke("space", Some(" "), Modifiers::default())));
    counted(cx, &fixture)
}

#[gpui_kit::test]
fn a_held_accent_shows_without_typing_and_composes_with_the_next_key(cx: &mut TestAppContext) {
    let (fixture, platform) = start(cx, r#""áb""#);
    platform.holds("´", Some("á"));
    assert!(press(cx, &fixture, stroke("´", Some("´"), Modifiers::default())));
    assert_eq!((input(cx, &fixture), composing(cx, &fixture)), (String::new(), "´".to_owned()));
    // Keys that only change a state are no key presses: the accent waits.
    let mut window = VisualTestContext::from_window(fixture.window.into(), cx);
    window.simulate_modifiers_change(Modifiers::shift());
    window.simulate_capslock_change(true);
    window.simulate_modifiers_change(Modifiers::default());
    fixture.frame(cx);
    assert_eq!(composing(cx, &fixture), "´");
    typed(cx, &fixture, "a");
    assert_eq!((input(cx, &fixture), composing(cx, &fixture)), ("á".to_owned(), String::new()));
    typed(cx, &fixture, "x");
    assert!(press(cx, &fixture, stroke("space", Some(" "), Modifiers::default())));
    let windows = counted(cx, &fixture);
    assert_eq!(windows, typed_on_linux(cx));
}

#[gpui_kit::test]
fn an_accent_the_system_composes_counts_as_the_key_it_makes(cx: &mut TestAppContext) {
    let (fixture, platform) = start(cx, r#""áb""#);
    platform.leaves();
    // Left alone: the system's input context takes the key.
    assert!(!press(cx, &fixture, stroke("e", Some("´"), Modifiers::alt())));
    fixture.ime(cx, |screen, window, cx| screen.replace_and_mark_text_in_range(None, "´", None, window, cx));
    assert_eq!((input(cx, &fixture), composing(cx, &fixture)), (String::new(), "´".to_owned()));
    fixture.ime(cx, |screen, window, cx| screen.replace_text_in_range(None, "á", window, cx));
    assert_eq!((input(cx, &fixture), composing(cx, &fixture)), ("á".to_owned(), String::new()));
    typed(cx, &fixture, "x");
    assert!(press(cx, &fixture, stroke("space", Some(" "), Modifiers::default())));
    let macos = counted(cx, &fixture);
    assert_eq!(macos, typed_on_linux(cx));
}

#[gpui_kit::test]
fn a_dropped_system_accent_leaves_a_later_composition_as_text(cx: &mut TestAppContext) {
    let (fixture, platform) = start(cx, r#""ねこ""#);
    platform.leaves();
    press(cx, &fixture, stroke("e", Some("´"), Modifiers::alt()));
    fixture.ime(cx, |screen, window, cx| screen.replace_and_mark_text_in_range(None, "´", None, window, cx));
    // Cancelled, then an input method is switched on.
    fixture.ime(cx, |screen, window, cx| screen.replace_and_mark_text_in_range(None, "", None, window, cx));
    fixture.ime(cx, |screen, window, cx| screen.replace_and_mark_text_in_range(None, "ね", None, window, cx));
    fixture.ime(cx, |screen, window, cx| screen.replace_text_in_range(None, "ね", window, cx));
    assert_eq!(input(cx, &fixture), "ね");
    assert_eq!(counted(cx, &fixture).0, 0.0);
}

#[gpui_kit::test]
fn what_the_system_makes_of_two_keys_is_typed(cx: &mut TestAppContext) {
    let (fixture, platform) = start(cx, r#""abcdefgh""#);
    // A pair that does not compose, then the same accent twice (a repeat of a
    // held key too), and two that differ.
    for (accent, second, made) in [("´", "x", "´x"), ("´", "´", "´´"), ("´", "^", "´^"), ("^", "space", "^")]
    {
        let before = input(cx, &fixture);
        platform.holds(accent, Some(made));
        assert!(press(cx, &fixture, stroke(accent, Some(accent), Modifiers::default())));
        let asked = platform.asked.get();
        let text = if second == "space" { " " } else { second };
        assert!(press(cx, &fixture, stroke(second, Some(text), Modifiers::default())));
        assert_eq!(input(cx, &fixture), before + made, "{accent} then {second}");
        assert_eq!(composing(cx, &fixture), "");
        // The key after an accent is not asked whether it is one.
        assert_eq!(platform.asked.get(), asked);
    }
    // With AltGr a key still types its character.
    let altgr = Modifiers { control: true, alt: true, ..Modifiers::default() };
    platform.holds("´", Some("é"));
    press(cx, &fixture, stroke("´", Some("´"), Modifiers::default()));
    let before = input(cx, &fixture);
    assert!(press(cx, &fixture, stroke("e", Some("€"), altgr)));
    assert_eq!(input(cx, &fixture), before + "é");
}

/// Where Option types characters (macOS), Control with Alt types none; what
/// was composed is typed text all the same.
#[gpui_kit::test]
fn a_composed_character_needs_no_modifiers(cx: &mut TestAppContext) {
    let mut words = setup(WORDS, "t", r#""abc""#);
    words.setup.host.option_types_characters = true;
    let fixture = open_with(cx, words, false);
    let platform = Platform::default();
    platform.join(cx, &fixture);
    let altgr = Modifiers { control: true, alt: true, ..Modifiers::default() };
    platform.holds("´", Some("é"));
    press(cx, &fixture, stroke("´", Some("´"), Modifiers::default()));
    press(cx, &fixture, stroke("e", Some("€"), altgr));
    assert_eq!(input(cx, &fixture), "é");
}

#[gpui_kit::test]
fn a_key_that_types_no_character_drops_the_accent_and_does_its_own(cx: &mut TestAppContext) {
    let (fixture, platform) = start(cx, r#""abcdefgh""#);
    let wait = |cx: &mut TestAppContext| {
        platform.holds("´", Some("á"));
        press(cx, &fixture, stroke("´", Some("´"), Modifiers::default()));
    };
    typed(cx, &fixture, "a");
    typed(cx, &fixture, "b");
    for (keystroke, left) in [
        (stroke("backspace", None, Modifiers::default()), "a"),
        (stroke("enter", None, Modifiers::default()), "a"),
        (stroke("tab", None, Modifiers::default()), "a"),
        (stroke("escape", None, Modifiers::default()), "a"),
        (stroke("c", None, Modifiers::control()), "a"),
    ] {
        wait(cx);
        let name = keystroke.key.clone();
        press(cx, &fixture, keystroke);
        assert_eq!(
            (input(cx, &fixture), composing(cx, &fixture)),
            (left.to_owned(), String::new()),
            "{name}"
        );
    }
    typed(cx, &fixture, "c");
    assert_eq!(input(cx, &fixture), "ac");
    // Another layout by now: the platform composes nothing.
    platform.holds("´", None);
    press(cx, &fixture, stroke("´", Some("´"), Modifiers::default()));
    typed(cx, &fixture, "d");
    assert_eq!(input(cx, &fixture), "acd");
}

#[gpui_kit::test]
fn after_a_change_of_layout_the_next_key_is_a_dead_key_of_its_own(cx: &mut TestAppContext) {
    let (fixture, platform) = start(cx, r#""abcdefgh""#);
    platform.holds("^", None);
    press(cx, &fixture, stroke("^", Some("^"), Modifiers::default()));
    // The accent of the layout before goes; this key is asked about.
    platform.holds("´", Some("é"));
    assert!(press(cx, &fixture, stroke("´", Some("´"), Modifiers::default())));
    assert_eq!((input(cx, &fixture), composing(cx, &fixture)), (String::new(), "´".to_owned()));
    typed(cx, &fixture, "e");
    assert_eq!(input(cx, &fixture), "é");
}

#[gpui_kit::test]
fn a_window_without_focus_and_a_new_test_forget_the_accent(cx: &mut TestAppContext) {
    let (fixture, platform) = start(cx, r#""abcdefgh""#);
    let wait = |cx: &mut TestAppContext| {
        platform.holds("´", Some("á"));
        press(cx, &fixture, stroke("´", Some("´"), Modifiers::default()));
    };
    typed(cx, &fixture, "a");
    wait(cx);
    VisualTestContext::from_window(fixture.window.into(), cx).deactivate_window();
    fixture.frame(cx);
    fixture.with(cx, |window, _| window.activate_window());
    fixture.frame(cx);
    assert_eq!(composing(cx, &fixture), "");
    typed(cx, &fixture, "b");
    assert_eq!(input(cx, &fixture), "ab");

    wait(cx);
    fixture.click(cx, "typing-restart");
    assert_eq!(fixture.status(cx), RunStatus::Waiting);
    typed(cx, &fixture, "c");
    assert_eq!(input(cx, &fixture), "c");
}

#[gpui_kit::test]
fn kana_input_judges_the_key_and_asks_nothing(cx: &mut TestAppContext) {
    let kana = r#"{"mode":"words","wordCount":15,"romajiInput":true,"romaji":{"inputMethod":"kana"}}"#;
    let fixture = open_with(cx, setup(kana, "japanese_hiragana", r#""ねこ""#), false);
    let platform = Platform::default();
    platform.join(cx, &fixture);
    press(cx, &fixture, stroke(",", Some(","), Modifiers::default()));
    assert_eq!(platform.asked.get(), 0);
}
