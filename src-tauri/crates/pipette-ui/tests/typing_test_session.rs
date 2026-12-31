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
#[allow(dead_code, reason = "this test uses a part of the device")]
#[path = "app/wire.rs"]
mod wire;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Keystroke, TestAppContext, px, size};
use pipette_js_json::Value;
use pipette_session::{SystemClock, TypingMode, TypingRecorder};
use pipette_typing_test::config::TypingTestConfig;
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::words::library::TextLibrary;
use pipette_ui::state::app_state;
use pipette_ui::typing_test::{
    SystemEntropy, TypingOptions, TypingPorts, TypingScreen, TypingSetup, TypingStore,
};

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
    let events = Arc::new(Events::default());
    let recorder = Arc::clone(&events) as Arc<dyn TypingRecorder>;
    let mut options = TypingOptions::default();
    options.host.recording_active = true;
    options.host.consent_accepted = true;

    let mut screen = None;
    let window = cx.open_window(size(px(1100.), px(900.)), |window, cx| {
        let ports = TypingPorts {
            store: Arc::new(Nothing),
            recorder,
            clock: Arc::new(SystemClock::default()),
            entropy: Box::new(SystemEntropy::default()),
            session: Some(app_state(cx).session.read(cx).handle().clone()),
        };
        let setup = TypingSetup {
            uid: "uid".to_owned(),
            device_name: String::new(),
            config: TypingTestConfig::default(),
            language: "english".to_owned(),
            library: TextLibrary::new(),
            history: Some(Vec::new()),
            run_logs: Default::default(),
            memory: None,
            options,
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

    cx.update_window(window.into(), |_, window, _| window.remove_window()).expect("open");
    drop(screen);
    rig.wait(cx, "the end of the typing test", |rig, cx| rig.snapshot(cx).matrix.typing.is_none());
}
