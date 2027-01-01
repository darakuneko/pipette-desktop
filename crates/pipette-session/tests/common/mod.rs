// SPDX-License-Identifier: GPL-2.0-or-later
// The session driven by hand, on the virtual keyboard in memory with faults,
// a manual clock and stand-ins for the files, the app config, the cloud and
// the recorder. No real device is reached.

#![allow(clippy::unwrap_used, dead_code, unused_imports)]

pub mod editing;
pub mod fakes;
pub mod rig;
pub mod wire;

use std::sync::Arc;

use pipette_js_json::{Object, Value};
use pipette_session::*;

pub use fakes::{FakeApp, FakeCloud, FakeFiles, FakeRecorder, Recorded};
pub use rig::Rig;

pub const UID: &str = "0x004b504754524956";
pub const OTHER_UID: &str = "0x1111111111111111";

pub const KC_A: u16 = 0x0004;
pub const KC_B: u16 = 0x0005;
pub const KC_C: u16 = 0x0006;
pub const KC_D: u16 = 0x0007;
pub const QK_BOOT_V6: u16 = 0x7c00;

pub const START_MS: u64 = 1_800_000_000_000;

pub struct Harness {
    pub clock: Arc<ManualClock>,
    pub rig: Arc<Rig>,
    pub files: Arc<FakeFiles>,
    pub app: Arc<FakeApp>,
    pub cloud: Arc<FakeCloud>,
    pub recorder: Arc<FakeRecorder>,
    pub session: SessionHandle,
    pub driver: Driver,
}

/// What a harness starts with, before the session reads it.
pub struct Setup {
    pub clock: Arc<ManualClock>,
    pub rig: Arc<Rig>,
    pub files: Arc<FakeFiles>,
    pub app: Arc<FakeApp>,
    pub cloud: Arc<FakeCloud>,
    pub recorder: Arc<FakeRecorder>,
}

impl Default for Setup {
    fn default() -> Self {
        let clock = Arc::new(ManualClock::new(START_MS));
        Self {
            rig: Arc::new(Rig::new(Arc::clone(&clock))),
            clock,
            files: Arc::default(),
            app: Arc::default(),
            cloud: Arc::default(),
            recorder: Arc::default(),
        }
    }
}

impl Setup {
    pub fn start(self) -> Harness {
        let deps = SessionDeps {
            clock: self.clock.clone(),
            device: self.rig.clone(),
            files: self.files.clone(),
            app: self.app.clone(),
            cloud: self.cloud.clone(),
            recorder: self.recorder.clone(),
            sleep: Arc::new(|_| {}),
            queue: KeyQueue::default(),
        };
        let (session, driver) = Driver::new(deps);
        Harness {
            clock: self.clock,
            rig: self.rig,
            files: self.files,
            app: self.app,
            cloud: self.cloud,
            recorder: self.recorder,
            session,
            driver,
        }
    }
}

impl Harness {
    pub fn new() -> Self {
        let mut harness = Setup::default().start();
        harness.run();
        harness
    }

    /// With the virtual keyboard open.
    pub fn connected() -> Self {
        let mut harness = Self::new();
        harness.connect();
        harness
    }

    /// The commands on what is open now.
    pub fn on(&self) -> KeyboardCommands<'_> {
        self.session.on(&self.snap())
    }

    pub fn run(&mut self) {
        self.driver.run_pending();
        self.session.queue().wait_idle();
    }

    pub fn advance(&mut self, ms: u64) {
        self.driver.advance(&self.clock, ms);
        self.session.queue().wait_idle();
    }

    pub fn snap(&self) -> Arc<Snapshot> {
        self.session.snapshot()
    }

    pub fn keyboard(&self) -> Arc<Keyboard> {
        self.snap().keyboard.clone().expect("a keyboard")
    }

    pub fn key(&self, layer: u8, row: u8, col: u8) -> i64 {
        self.keyboard().keycode(layer, row, col).unwrap()
    }

    /// Runs what was sent and returns its answer.
    pub fn answer<T>(&mut self, mut ticket: Ticket<T>) -> T {
        self.run();
        ticket.try_take().expect("an answer").expect("the session is open")
    }

    pub fn connect(&mut self) {
        let device = self.rig.virtual_keyboard();
        let ticket = self.session.connect(device);
        assert_eq!(self.answer(ticket), Ok(()));
    }

    pub fn disconnect(&mut self) {
        let ticket = self.on().disconnect();
        assert_eq!(self.answer(ticket), Ok(()));
    }

    pub fn set_key(&mut self, layer: u8, row: u8, col: u8, keycode: u16) -> EditResult {
        let ticket = self.on().set_keycode(layer, Slot::Key { row, col }, keycode, None);
        self.answer(ticket)
    }

    pub fn patch(&mut self, key: &str, value: Value) -> Result<(), PatchError> {
        let mut patch = Object::new();
        patch.insert(key, value);
        let uid = self.snap().settings.as_ref().map(|s| s.uid.clone()).unwrap_or_default();
        let ticket = self.session.patch_settings(&uid, patch);
        self.answer(ticket)
    }

    pub fn record(&mut self, on: bool) {
        self.patch("typingRecordEnabled", Value::Bool(on)).unwrap();
    }

    /// Holds the unlock keys until the prompt is gone.
    pub fn hold_unlock_keys(&mut self) {
        self.rig.controller().set_unlock_counter_max(3);
        self.rig.controller().hold_keys(&[(0, 0), (0, 1)]);
    }

    pub fn unlock(&mut self) {
        // The virtual keyboard stays unlocked until it is told to lock.
        if self.keyboard().unlocked() {
            return;
        }
        self.on().request_unlock(false);
        self.run();
        self.finish_unlock();
    }

    /// Completes the open prompt.
    pub fn finish_unlock(&mut self) {
        assert!(self.snap().unlock.is_some(), "no prompt is open");
        self.hold_unlock_keys();
        self.advance(1_000);
        self.rig.controller().release_all();
        self.run();
        assert!(self.snap().unlock.is_none());
        assert!(self.keyboard().unlocked());
    }

    /// The settings file of a keyboard as an object.
    pub fn settings_file(&self, uid: &str) -> Object {
        let text = self.files.content(uid).expect("a settings file");
        pipette_js_json::parse(&text).unwrap().as_object().unwrap().clone()
    }
}

pub fn text(value: &str) -> Value {
    Value::from(value)
}
