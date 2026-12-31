// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test screen in a headless window: keys, input methods, focus,
//! timers, and that results and paused tests are kept.

mod typing_support;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, EntityInputHandler as _, Keystroke, Modifiers, TestAppContext, VisualTestContext,
};
use pipette_js_json::Value;
use pipette_typing_test::run_state::RunStatus;
use typing_support::screen::{Fixture, WORDS, open, open_with, setup};
use typing_support::{json, lock};

#[gpui_kit::test]
fn keys_are_typed_and_the_words_laid_out_again_only_past_a_word(cx: &mut TestAppContext) {
    let fixture = open(cx);
    assert!(fixture.exists(cx, "typing-words"));
    assert_eq!(fixture.status(cx), RunStatus::Waiting);
    let built = fixture.layouts(cx);

    fixture.keys(cx, "a b x");
    assert_eq!(fixture.status(cx), RunStatus::Running);
    assert_eq!(fixture.input(cx), (0, "abx".to_owned()));
    fixture.keys(cx, "space a");
    assert_eq!(fixture.input(cx), (1, "a".to_owned()));
    assert_eq!(fixture.layouts(cx), built);

    fixture.keys(cx, "b c d");
    assert_eq!(fixture.layouts(cx), built + 1);
    fixture.keys(cx, "backspace");
    assert_eq!(fixture.layouts(cx), built + 2);
}

#[gpui_kit::test]
fn tab_stays_with_the_test_and_shortcuts_pass_it(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.keys(cx, "tab a");
    assert_eq!(fixture.input(cx), (0, "a".to_owned()));
    fixture.keys(cx, "ctrl-b");
    assert_eq!(fixture.input(cx), (0, "a".to_owned()));
}

#[gpui_kit::test]
fn a_held_key_is_a_repeat(cx: &mut TestAppContext) {
    let fixture = open(cx);
    let press = |cx: &mut TestAppContext, is_held: bool| {
        fixture.ime(cx, |screen, _, cx| {
            let keystroke = Keystroke::parse("a").expect("a keystroke");
            screen.take_key(&keystroke, Modifiers::default(), Some(38), is_held, cx);
        });
        fixture.screen.read_with(cx, |screen, _| screen.last_key_repeated())
    };
    assert!(!press(cx, false));
    // X11 sends a held key again without saying so; the other systems say so,
    // and a key sent again without that is a new press there.
    assert_eq!(press(cx, false), cfg!(any(target_os = "linux", target_os = "freebsd")));
    assert!(press(cx, true));
}

#[gpui_kit::test]
fn a_composition_reaches_the_run_and_asks_to_turn_the_ime_off(cx: &mut TestAppContext) {
    let romaji = r#"{"mode":"words","wordCount":15,"romajiInput":true}"#;
    let fixture = open_with(cx, setup(romaji, "japanese_hiragana", r#""ねこ""#), false);
    assert!(fixture.exists(cx, "typing-guide"));
    assert!(!fixture.exists(cx, "typing-ime-hint"));

    fixture.ime(cx, |screen, window, cx| {
        screen.replace_and_mark_text_in_range(None, "ね", None, window, cx);
    });
    assert!(fixture.exists(cx, "typing-ime-hint"));
    fixture.ime(cx, |screen, window, cx| screen.replace_text_in_range(None, "ね", window, cx));
    // Romaji input takes keys only.
    assert_eq!(fixture.input(cx), (0, String::new()));
}

#[gpui_kit::test]
fn composed_text_shows_and_is_typed_in_direct_input(cx: &mut TestAppContext) {
    let fixture = open_with(cx, setup(WORDS, "t", r#""ねこ""#), false);
    let composing = |cx: &mut TestAppContext| {
        fixture.read(cx, |host| host.state().composition_text.to_string_lossy().into_owned())
    };
    fixture.ime(cx, |screen, window, cx| {
        screen.replace_and_mark_text_in_range(None, "ね", None, window, cx);
    });
    assert_eq!(composing(cx), "ね");
    assert!(!fixture.exists(cx, "typing-ime-hint"));
    fixture.ime(cx, |screen, window, cx| screen.replace_text_in_range(None, "ね", window, cx));
    assert_eq!((composing(cx), fixture.input(cx)), (String::new(), (0, "ね".to_owned())));
}

#[gpui_kit::test]
fn a_dead_key_composes_without_typing_until_it_is_complete(cx: &mut TestAppContext) {
    let fixture = open_with(cx, setup(WORDS, "t", r#""áb""#), false);
    // As X11 reports it: the composed text, then a key that types nothing.
    fixture.ime(cx, |screen, window, cx| {
        screen.replace_and_mark_text_in_range(None, "´", None, window, cx);
        let dead = Keystroke { key: "dead_acute".into(), ..Keystroke::default() };
        assert!(screen.take_key(&dead, Modifiers::default(), Some(34), false, cx));
    });
    assert_eq!(fixture.input(cx), (0, String::new()));
    fixture.ime(cx, |screen, _, cx| {
        let typed = Keystroke { key: "aacute".into(), key_char: Some("á".into()), ..Keystroke::default() };
        screen.take_key(&typed, Modifiers::default(), Some(38), false, cx);
    });
    assert_eq!(fixture.input(cx), (0, "á".to_owned()));
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
#[gpui_kit::test]
fn committed_text_is_typed_in_direct_input(cx: &mut TestAppContext) {
    let fixture = open_with(cx, setup(WORDS, "t", r#""élan""#), false);
    fixture.ime(cx, |screen, window, cx| screen.replace_text_in_range(None, "e\u{301}l", window, cx));
    assert_eq!(fixture.input(cx), (0, "él".to_owned()));
    // A space the input method swallowed as a key.
    fixture.ime(cx, |screen, window, cx| screen.replace_text_in_range(None, "\u{3000}", window, cx));
    assert_eq!(fixture.input(cx), (1, String::new()));
}

#[gpui_kit::test]
fn a_window_without_focus_pauses_and_forgets_held_keys(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.keys(cx, "a");
    assert!(!fixture.exists(cx, "typing-paused"));
    VisualTestContext::from_window(fixture.window.into(), cx).deactivate_window();
    fixture.frame(cx);
    assert!(fixture.exists(cx, "typing-paused"));
}

#[gpui_kit::test]
fn the_countdown_and_the_time_limit_run_on_their_own_and_the_result_is_kept(cx: &mut TestAppContext) {
    let timed = r#"{"mode":"time","duration":15}"#;
    let fixture = open_with(cx, setup(timed, "t", r#""abc""#), true);
    assert_eq!(fixture.status(cx), RunStatus::Countdown);
    fixture.advance(cx, 3);
    assert_eq!(fixture.status(cx), RunStatus::Waiting);
    fixture.keys(cx, "a b c space");
    fixture.advance(cx, 16);
    assert_eq!(fixture.status(cx), RunStatus::Finished);
    assert_eq!(fixture.kept.calls("result uid").len(), 1);
    assert!(!fixture.exists(cx, "typing-words"));

    fixture.click(cx, "typing-result-name");
    fixture.with(cx, |window, cx| window.click(gpui_kit::ElementId::from(("typing-name-chip", 0usize)), cx));
    fixture.frame(cx);
    fixture.with(cx, |window, cx| window.click(gpui_kit::ElementId::from(("typing-name-chip", 0usize)), cx));
    fixture.frame(cx);
    // The keys typed in the dialog are not the test's; Enter saves.
    fixture.keys(cx, "x enter");
    assert_eq!(fixture.kept.calls("rename"), ["rename Board_Boardx"]);
    assert_eq!(fixture.status(cx), RunStatus::Finished);
    fixture.click(cx, "typing-start");
    assert_eq!(fixture.status(cx), RunStatus::Waiting);
}

#[gpui_kit::test]
fn a_run_whose_time_is_up_is_saved_when_the_window_closes(cx: &mut TestAppContext) {
    let timed = r#"{"mode":"time","duration":15}"#;
    let fixture = open_with(cx, setup(timed, "t", r#""abc""#), false);
    fixture.keys(cx, "a b c space");
    // The clock moves on without the screen's timer, as after a sleep.
    fixture.clock.advance(20_000);
    let Fixture { window, screen, kept, .. } = fixture;
    cx.update_window(window.into(), |_, window, _| window.remove_window()).expect("open");
    drop(screen);
    cx.run_until_parked();
    assert_eq!(kept.calls("result uid").len(), 1);
}

const TEXT: &str = r#"{"mode":"fileImport","textId":"text"}"#;

fn record() -> Value {
    json(
        r#"{"meta":{"id":"text","name":"Text","filename":"a.json"},"data":{"name":"Text","text":"ab cd\nef gh"}}"#,
    )
}

#[gpui_kit::test]
fn an_imported_text_is_read_paused_and_resumed(cx: &mut TestAppContext) {
    let start = setup(TEXT, "t", r#""abc""#);
    lock(&start.services.records).push(record());
    let fixture = open_with(cx, start, false);
    assert_eq!(fixture.services.called("text "), ["text text"]);
    assert_eq!(fixture.read(cx, |host| host.state().words.len()), 4);

    fixture.keys(cx, "a b space c");
    fixture.click(cx, "typing-pause");
    assert_eq!(fixture.status(cx), RunStatus::Paused);
    assert_eq!(fixture.kept.calls("memory"), ["memory uid text"]);

    fixture.click(cx, "typing-resume");
    fixture.click(cx, "typing-resume-resume");
    assert_eq!(fixture.status(cx), RunStatus::Running);
    assert_eq!(fixture.input(cx), (1, "c".to_owned()));
}

#[gpui_kit::test]
fn a_view_only_screen_takes_no_keys(cx: &mut TestAppContext) {
    let mut start = setup(WORDS, "t", r#""abc""#);
    start.setup.host.view_only = true;
    let fixture = open_with(cx, start, false);
    fixture.keys(cx, "a");
    assert_eq!(fixture.input(cx), (0, String::new()));
    assert!(!fixture.exists(cx, "typing-start"));
}
