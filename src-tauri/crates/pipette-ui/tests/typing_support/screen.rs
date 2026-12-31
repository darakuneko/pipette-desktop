// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test screen in a headless window with stand-in services.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, AppContext as _, ElementId, Entity, Keystroke, TestAppContext, VisualTestContext, Window,
    WindowHandle, px, size,
};
use pipette_session::{ManualClock, TypingRecorder};
use pipette_typing_test::config::TypingTestConfig;
use pipette_typing_test::host::{HostOptions, TypingTestHost};
use pipette_typing_test::run_state::RunStatus;
use pipette_typing_test::words::library::TextLibrary;
use pipette_ui::typing_test::{
    SystemEntropy, TypingPorts, TypingPrefs, TypingScreen, TypingServices, TypingSettings, TypingSetup,
    TypingStore,
};

use super::{Kept, Services, json, lock};

pub fn config(text: &str) -> TypingTestConfig {
    TypingTestConfig::from_value(&json(text)).expect("a config")
}

/// A screen's start with the word list `words` of `language`.
pub struct Start {
    pub setup: TypingSetup,
    pub services: Arc<Services>,
}

pub fn setup(config_json: &str, language: &str, words: &str) -> Start {
    let services = Services::new();
    lock(&services.packs).insert(language.to_owned(), json(&format!(r#"{{"words":[{words}]}}"#)));
    let mut library = TextLibrary::new();
    assert!(library.insert_language(language, &json(&format!(r#"{{"words":[{words}]}}"#))));
    let prefs =
        TypingPrefs { config: config(config_json), language: language.to_owned(), ..TypingPrefs::default() };
    let setup = TypingSetup {
        uid: "uid".to_owned(),
        device_name: "Board".to_owned(),
        prefs,
        host: HostOptions::default(),
        layers: vec!["0".into(), "1".into()],
        library,
        run_logs: Default::default(),
    };
    Start { setup, services }
}

pub const WORDS: &str = r#"{"mode":"words","wordCount":15}"#;

pub struct Fixture {
    pub window: WindowHandle<Root>,
    pub screen: Entity<TypingScreen>,
    pub kept: Arc<Kept>,
    pub services: Arc<Services>,
    pub clock: Arc<ManualClock>,
}

pub fn open_with(cx: &mut TestAppContext, start: Start, countdown: bool) -> Fixture {
    cx.update(pipette_ui::app::init);
    let Start { setup, services } = start;
    let kept = Arc::new(Kept::default());
    let clock = Arc::new(ManualClock::new(1_000_000));
    let ports = TypingPorts {
        store: Arc::clone(&kept) as Arc<dyn TypingStore>,
        settings: Arc::clone(&kept) as Arc<dyn TypingSettings>,
        services: Arc::clone(&services) as Arc<dyn TypingServices>,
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
    let fixture = Fixture { window, screen: screen.expect("built"), kept, services, clock };
    VisualTestContext::from_window(window.into(), cx).update(|window, _| window.activate_window());
    fixture.screen.update(cx, |screen, cx| screen.begin(countdown, cx));
    fixture.frame(cx);
    fixture
}

pub fn open(cx: &mut TestAppContext) -> Fixture {
    open_with(cx, setup(WORDS, "t", r#""abc""#), false)
}

impl Fixture {
    pub fn with<R>(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let result = cx.update_window(self.window.into(), |_, window, cx| act(window, cx)).expect("open");
        cx.run_until_parked();
        result
    }

    pub fn frame(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        self.with(cx, |window, cx| window.render_frame(cx));
        self.with(cx, |window, cx| window.render_frame(cx));
    }

    pub fn keys(&self, cx: &mut TestAppContext, keys: &'static str) {
        for key in keys.split(' ') {
            let keystroke = Keystroke::parse(key).expect("a keystroke");
            self.with(cx, |window, cx| {
                window.dispatch_keystroke(keystroke, cx);
            });
            self.frame(cx);
        }
    }

    /// Calls the screen as the platform's input method does.
    pub fn ime(
        &self,
        cx: &mut TestAppContext,
        act: impl FnOnce(&mut TypingScreen, &mut Window, &mut gpui_kit::Context<TypingScreen>),
    ) {
        let screen = self.screen.clone();
        self.with(cx, |window, cx| screen.update(cx, |screen, cx| act(screen, window, cx)));
        self.frame(cx);
    }

    pub fn advance(&self, cx: &mut TestAppContext, seconds: u64) {
        for _ in 0..seconds {
            self.clock.advance(1000);
            cx.executor().advance_clock(Duration::from_secs(1));
            self.frame(cx);
        }
    }

    pub fn read<R>(&self, cx: &mut TestAppContext, read: impl FnOnce(&TypingTestHost) -> R) -> R {
        self.screen.read_with(cx, |screen, _| screen.with_host(read))
    }

    pub fn input(&self, cx: &mut TestAppContext) -> (usize, String) {
        self.read(cx, |host| {
            (host.state().current_word_index, host.state().current_input.to_string_lossy().into_owned())
        })
    }

    pub fn status(&self, cx: &mut TestAppContext) -> RunStatus {
        self.read(cx, |host| host.state().status)
    }

    pub fn exists(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) -> bool {
        let id = id.into();
        self.with(cx, |window, _| window.try_find(id).is_some())
    }

    pub fn click(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) {
        let id = id.into();
        self.with(cx, |window, cx| window.click(id, cx));
        self.frame(cx);
    }

    pub fn layouts(&self, cx: &mut TestAppContext) -> usize {
        self.screen.read_with(cx, |screen, _| screen.layouts_built())
    }
}
