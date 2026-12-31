// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test screen in a headless window: keys, input methods, focus,
//! timers, and that results and paused tests are kept.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, AppContext as _, Entity, EntityInputHandler as _, Keystroke, Modifiers, TestAppContext,
    VisualTestContext, Window, WindowHandle, px, size,
};
use pipette_js_json::Value;
use pipette_session::{ManualClock, TypingRecorder};
use pipette_typing_test::config::TypingTestConfig;
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::run_state::RunStatus;
use pipette_typing_test::words::library::TextLibrary;
use pipette_ui::typing_test::{
    Supplied, SystemEntropy, TypingEvent, TypingOptions, TypingPorts, TypingScreen, TypingSetup, TypingStore,
};

/// What the screen asked to keep and record.
#[derive(Default)]
struct Kept {
    calls: Mutex<Vec<String>>,
    memory: Mutex<Option<TypingTestMemory>>,
}

impl Kept {
    fn push(&self, call: String) {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner).push(call);
    }

    fn calls(&self, of: &str) -> Vec<String> {
        let calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
        calls.iter().filter(|call| call.starts_with(of)).cloned().collect()
    }
}

impl TypingStore for Kept {
    fn save_result(&self, uid: &str, result: &TypingTestResult) {
        self.push(format!("result {uid} {}", result.wpm()));
    }

    fn rename_result(&self, _: &str, _: &str, name: &str) {
        self.push(format!("rename {name}"));
    }

    fn save_run_log(&self, _: &str, _: &RunKeystrokeLog) {
        self.push("log".to_owned());
    }

    fn save_memory(&self, uid: &str, memory: &TypingTestMemory) {
        *self.memory.lock().unwrap_or_else(PoisonError::into_inner) = Some(memory.clone());
        self.push(format!("memory {uid} {}", memory.text_id));
    }

    fn clear_memory(&self, uid: &str) {
        self.push(format!("clear {uid}"));
    }
}

impl TypingRecorder for Kept {
    fn event(&self, _: Value) {
        self.push("event".to_owned());
    }

    fn flush(&self, uid: &str) {
        self.push(format!("flush {uid}"));
    }

    fn keymap_snapshot(&self, _: Value) {}
}

struct Fixture {
    window: WindowHandle<Root>,
    screen: Entity<TypingScreen>,
    kept: Arc<Kept>,
    clock: Arc<ManualClock>,
}

fn json(text: &str) -> Value {
    pipette_js_json::parse(text).expect("json")
}

fn config(text: &str) -> TypingTestConfig {
    TypingTestConfig::from_value(&json(text)).expect("a config")
}

fn setup(config_json: &str, language: &str, words: &str) -> TypingSetup {
    let mut library = TextLibrary::new();
    assert!(library.insert_language(language, &json(&format!(r#"{{"words":[{words}]}}"#))));
    TypingSetup {
        uid: "uid".to_owned(),
        device_name: "Board".to_owned(),
        config: config(config_json),
        language: language.to_owned(),
        library,
        history: Some(Vec::new()),
        run_logs: Default::default(),
        memory: None,
        options: TypingOptions::default(),
    }
}

const WORDS: &str = r#"{"mode":"words","wordCount":15}"#;

fn open_with(cx: &mut TestAppContext, setup: TypingSetup, countdown: bool) -> Fixture {
    cx.update(pipette_ui::app::init);
    let kept = Arc::new(Kept::default());
    let clock = Arc::new(ManualClock::new(1_000_000));
    let ports = TypingPorts {
        store: Arc::clone(&kept) as Arc<dyn TypingStore>,
        recorder: Arc::clone(&kept) as Arc<dyn TypingRecorder>,
        clock: Arc::clone(&clock) as _,
        entropy: Box::new(SystemEntropy::default()),
        session: None,
    };
    let mut screen = None;
    let window = cx.open_window(size(px(1100.), px(900.)), |window, cx| {
        let view = cx.new(|cx| TypingScreen::new(setup, ports, window, cx));
        screen = Some(view.clone());
        Root::new(view, window, cx)
    });
    let fixture = Fixture { window, screen: screen.expect("built"), kept, clock };
    VisualTestContext::from_window(window.into(), cx).update(|window, _| window.activate_window());
    fixture.screen.update(cx, |screen, cx| screen.begin(countdown, cx));
    fixture.frame(cx);
    fixture
}

fn open(cx: &mut TestAppContext) -> Fixture {
    open_with(cx, setup(WORDS, "t", r#""abc""#), false)
}

impl Fixture {
    fn with<R>(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let result = cx.update_window(self.window.into(), |_, window, cx| act(window, cx)).expect("open");
        cx.run_until_parked();
        result
    }

    fn frame(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        self.with(cx, |window, cx| window.render_frame(cx));
        self.with(cx, |window, cx| window.render_frame(cx));
    }

    fn keys(&self, cx: &mut TestAppContext, keys: &'static str) {
        for key in keys.split(' ') {
            let keystroke = Keystroke::parse(key).expect("a keystroke");
            self.with(cx, |window, cx| {
                window.dispatch_keystroke(keystroke, cx);
            });
            self.frame(cx);
        }
    }

    /// Calls the screen as the platform's input method does.
    fn ime(
        &self,
        cx: &mut TestAppContext,
        act: impl FnOnce(&mut TypingScreen, &mut Window, &mut gpui_kit::Context<TypingScreen>),
    ) {
        let screen = self.screen.clone();
        self.with(cx, |window, cx| screen.update(cx, |screen, cx| act(screen, window, cx)));
        self.frame(cx);
    }

    fn advance(&self, cx: &mut TestAppContext, seconds: u64) {
        for _ in 0..seconds {
            self.clock.advance(1000);
            cx.executor().advance_clock(Duration::from_secs(1));
            self.frame(cx);
        }
    }

    fn read<R>(
        &self,
        cx: &mut TestAppContext,
        read: impl FnOnce(&pipette_typing_test::host::TypingTestHost) -> R,
    ) -> R {
        self.screen.read_with(cx, |screen, _| screen.with_host(read))
    }

    fn input(&self, cx: &mut TestAppContext) -> (usize, String) {
        self.read(cx, |host| {
            (host.state().current_word_index, host.state().current_input.to_string_lossy().into_owned())
        })
    }

    fn status(&self, cx: &mut TestAppContext) -> RunStatus {
        self.read(cx, |host| host.state().status)
    }

    fn exists(&self, cx: &mut TestAppContext, id: &'static str) -> bool {
        self.with(cx, |window, _| window.try_find(id).is_some())
    }

    fn click(&self, cx: &mut TestAppContext, id: &'static str) {
        self.with(cx, |window, cx| window.click(id, cx));
        self.frame(cx);
    }

    fn layouts(&self, cx: &mut TestAppContext) -> usize {
        self.screen.read_with(cx, |screen, _| screen.layouts_built())
    }
}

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
    // X11 sends a held key again without saying so.
    for _ in 0..2 {
        fixture.ime(cx, |screen, _, cx| {
            let keystroke = Keystroke::parse("a").expect("a keystroke");
            screen.take_key(&keystroke, Modifiers::default(), Some(38), false, cx);
        });
    }
    let repeats = fixture.screen.read_with(cx, |screen, _| screen.last_key_repeated());
    assert!(repeats);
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
fn an_imported_text_is_asked_for_paused_and_resumed(cx: &mut TestAppContext) {
    let mut start = setup(TEXT, "t", r#""abc""#);
    start.memory = None;
    let fixture = open_with(cx, start, false);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    let _subscription = cx.update(|cx| {
        cx.subscribe(&fixture.screen, move |_, event: &TypingEvent, _| {
            let TypingEvent::Load(pending) = event;
            seen.lock().unwrap_or_else(PoisonError::into_inner).push(pending.clone());
        })
    });
    // The first request came before the subscription; ask again.
    fixture.screen.update(cx, |screen, cx| screen.begin(false, cx));
    cx.run_until_parked();
    let pending = asked.lock().unwrap_or_else(PoisonError::into_inner).pop().expect("a request");
    fixture.screen.update(cx, |screen, cx| screen.supply(*pending, Supplied::FileImport(record()), cx));
    fixture.frame(cx);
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
    start.options.host.view_only = true;
    let fixture = open_with(cx, start, false);
    fixture.keys(cx, "a");
    assert_eq!(fixture.input(cx), (0, String::new()));
    assert!(!fixture.exists(cx, "typing-start"));
}
