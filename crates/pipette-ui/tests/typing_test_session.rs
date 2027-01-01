// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test screen on a session with the virtual keyboard: the host
//! is fed by the key matrix, and the screen leaves the typing mode with its
//! window.

#![allow(clippy::unwrap_used, reason = "the rig is test code")]

#[allow(dead_code, reason = "this test uses a part of the tray")]
#[path = "app/os.rs"]
mod os;
#[allow(dead_code, reason = "this test uses a part of the rig")]
#[path = "app/rig.rs"]
mod rig;
#[allow(dead_code, reason = "this test uses the services only")]
#[path = "ui/typing_support/services.rs"]
mod services;
#[allow(dead_code, reason = "this test uses a part of the device")]
#[path = "app/wire.rs"]
mod wire;

use std::sync::Arc;

use services::Services;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Keystroke, TestAppContext, px, size};
use pipette_js_json::{Object, Value};
use pipette_session::{SystemClock, TypingMode, TypingRecorder};
use pipette_typing_test::config::TypingTestConfig;
use pipette_typing_test::host::HostOptions;
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::run_state::RunStatus;
use pipette_typing_test::words::library::TextLibrary;
use pipette_ui::state::app_state;
use pipette_ui::typing_test::{
    SystemEntropy, TypingPorts, TypingPrefs, TypingScreen, TypingSetup, TypingStore,
};

const KC_A: u16 = 0x04;
const MO_1: u16 = 0x5221;

#[derive(Default)]
struct Events(AtomicUsize);

impl TypingRecorder for Events {
    fn event(&self, _: Value) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn flush(&self, _: &str) {}
    fn keymap_snapshot(&self, _: Value) {}
}

struct Nothing;

impl TypingStore for Nothing {
    fn delete_result(&self, _: &str, _: &str) {}
    fn save_result(&self, _: &str, _: &TypingTestResult) {}
    fn rename_result(&self, _: &str, _: &str, _: &str) {}
    fn save_run_log(&self, _: &str, _: &RunKeystrokeLog) {}
    fn save_memory(&self, _: &str, _: &TypingTestMemory) {}
    fn clear_memory(&self, _: &str) {}
}

#[gpui_kit::test]
fn the_matrix_reaches_the_host_and_closing_the_window_ends_the_mode(cx: &mut TestAppContext) {
    let rig = rig::start(cx, "");
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().expect("a keyboard").uid();
    // A setting of a later version in the stored config.
    cx.update(|cx| {
        let session = app_state(cx).session.read(cx).handle().clone();
        let config = pipette_js_json::parse(
            r#"{"mode":"words","wordCount":30,"punctuation":false,"numbers":false,"later":"kept"}"#,
        )
        .expect("json");
        let mut patch = Object::new();
        patch.insert("typingTestConfig", config);
        drop(session.patch_settings(&uid, patch));
    });
    let file = rig.settings_file(&uid);
    let stored = || std::fs::read_to_string(&file).unwrap_or_default();
    rig.wait(cx, "the stored config", |_, _| stored().contains("later"));
    let events = Arc::new(Events::default());
    let recorder = Arc::clone(&events) as Arc<dyn TypingRecorder>;
    let switches = HostOptions { recording_active: true, consent_accepted: true, ..HostOptions::default() };

    let mut screen = None;
    let window = cx.open_window(size(px(1100.), px(900.)), |window, cx| {
        let session = app_state(cx).session.read(cx).handle().clone();
        let ports = TypingPorts {
            store: Arc::new(Nothing),
            settings: Arc::new(session.clone()),
            services: Services::new(),
            recorder,
            clock: Arc::new(SystemClock::default()),
            entropy: Box::new(SystemEntropy::default()),
            session: Some(session),
        };
        let setup = TypingSetup {
            uid: uid.clone(),
            device_name: String::new(),
            prefs: TypingPrefs::default(),
            host: switches,
            layers: Vec::new(),
            library: TextLibrary::new(),
            run_logs: Default::default(),
        };
        let view = cx.new(|cx| TypingScreen::new(setup, ports, window, cx));
        screen = Some(view.clone());
        Root::new(view, window, cx)
    });
    let screen = screen.expect("built");
    // The typing test reads the matrix, so the keyboard is unlocked first.
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the typing test", |rig, cx| rig.snapshot(cx).matrix.typing == Some(TypingMode::Test));
    cx.update_window(window.into(), |_, window, _| window.activate_window()).expect("open");
    screen.update(cx, |screen, cx| screen.begin(false, cx));
    cx.run_until_parked();

    // The session records the matrix of the run itself; the layer the test
    // follows shows that the frames reach the host.
    let layer_key = (0..14).find(|&col| rig.plug.key(0, 4, col) == MO_1).expect("an MO(1) key");
    let layer = |cx: &mut TestAppContext| {
        screen.read_with(cx, |screen, _| screen.with_host(|host| host.effective_layer()))
    };
    assert_eq!(layer(cx), 0);
    rig.plug.press(4, i32::try_from(layer_key).expect("a column"));
    rig.wait(cx, "the layer", |_, cx| layer(cx) == 1);
    rig.plug.release(4, i32::try_from(layer_key).expect("a column"));
    rig.wait(cx, "the layer back", |_, cx| layer(cx) == 0);

    // What the view types goes to the recorder it was given.
    cx.update_window(window.into(), |_, window, cx| window.render_frame(cx)).expect("open");
    cx.run_until_parked();
    let before = events.0.load(Ordering::SeqCst);
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_keystroke(Keystroke::parse("a").expect("a keystroke"), cx);
    })
    .expect("open");
    assert!(events.0.load(Ordering::SeqCst) > before);

    // A change made in the panel is written beside what it does not know.
    cx.update_window(window.into(), |_, window, cx| window.click("typing-punctuation", cx)).expect("open");
    rig.wait(cx, "the changed config", |_, _| {
        stored().contains(r#""punctuation":true"#) || stored().contains(r#""punctuation": true"#)
    });
    assert!(stored().contains("later"), "{}", stored());

    cx.update_window(window.into(), |_, window, _| window.remove_window()).expect("open");
    drop(screen);
    rig.wait(cx, "the end of the typing test", |rig, cx| rig.snapshot(cx).matrix.typing.is_none());
}

#[gpui_kit::test]
fn a_run_recorded_from_the_matrix_ends_on_its_timeline(cx: &mut TestAppContext) {
    let rig = rig::start(cx, "");
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().expect("a keyboard").uid();
    let switches = HostOptions { recording_active: true, consent_accepted: true, ..HostOptions::default() };
    let mut screen = None;
    let window = cx.open_window(size(px(1100.), px(900.)), |window, cx| {
        let session = app_state(cx).session.read(cx).handle().clone();
        let ports = TypingPorts {
            store: Arc::new(Nothing),
            settings: Arc::new(session.clone()),
            services: Services::new(),
            recorder: Arc::new(Events::default()),
            clock: Arc::new(SystemClock::default()),
            entropy: Box::new(SystemEntropy::default()),
            session: Some(session),
        };
        let mut library = TextLibrary::new();
        let words = pipette_js_json::parse(r#"{"words":["a"]}"#).expect("json");
        assert!(library.insert_language("t", &words));
        let config = pipette_js_json::parse(r#"{"mode":"words","wordCount":1}"#).expect("json");
        let prefs = TypingPrefs {
            config: TypingTestConfig::from_value(&config).expect("a config"),
            language: "t".to_owned(),
            ..TypingPrefs::default()
        };
        let setup = TypingSetup {
            uid: uid.clone(),
            device_name: String::new(),
            prefs,
            host: switches,
            layers: Vec::new(),
            library,
            run_logs: Default::default(),
        };
        let view = cx.new(|cx| TypingScreen::new(setup, ports, window, cx));
        screen = Some(view.clone());
        Root::new(view, window, cx)
    });
    let screen = screen.expect("built");
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the typing test", |rig, cx| rig.snapshot(cx).matrix.typing == Some(TypingMode::Test));
    cx.update_window(window.into(), |_, window, _| window.activate_window()).expect("open");
    screen.update(cx, |screen, cx| screen.begin(false, cx));
    cx.run_until_parked();

    // The key of `a` goes down on the matrix and the letter reaches the view,
    // as it does from a keyboard.
    let col = (0..14).find(|&col| (0..5).any(|row| rig.plug.key(0, row, col) == KC_A)).expect("an A key");
    let row = (0..5).find(|&row| rig.plug.key(0, row, col) == KC_A).expect("an A key");
    let (row, col) = (i32::try_from(row).expect("a row"), i32::try_from(col).expect("a column"));
    let pressed = (u32::try_from(row).expect("a row"), u32::try_from(col).expect("a column"));
    rig.plug.press(row, col);
    rig.wait(cx, "the press", |rig, cx| rig.snapshot(cx).matrix.pressed.contains(&pressed));
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_keystroke(Keystroke::parse("a").expect("a keystroke"), cx);
    })
    .expect("open");
    rig.plug.release(row, col);
    rig.wait(cx, "the release", |rig, cx| !rig.snapshot(cx).matrix.pressed.contains(&pressed));
    rig.wait(cx, "the end of the run", |_, cx| {
        screen.read_with(cx, |screen, _| screen.with_host(|host| host.state().status == RunStatus::Finished))
    });
    rig.wait(cx, "the timeline", |_, cx| {
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            window.try_find("typing-timeline-panel").is_some()
        })
        .expect("open")
    });
    cx.update_window(window.into(), |_, window, _| window.remove_window()).expect("open");
}
