// SPDX-License-Identifier: GPL-2.0-or-later
//! The recorder's side of the matrix poll: the frames become analytics events
//! while recording is on (`useInputModes.ts`, `use-typing-analytics-sink.ts`),
//! the layer indicator follows the held layer keys, and the tray's keystroke
//! count (`useRecKeystrokeCounter.ts`).

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

use pipette_js_json::{Object, Value};
use pipette_typing_test::analytics::{AnalyticsEvent, AnalyticsHooks, KeystrokeKind};
use pipette_typing_test::config::TypingTestConfig;
use pipette_typing_test::matrix::layers::MatrixKey;
use pipette_typing_test::matrix::tracker::{FrameRun, MatrixFrame, MatrixTracker};
use pipette_typing_test::run_state::{RunStatus, TypingTestState};
use pipette_typing_test::words::supply::WordsForConfig;

use crate::ports::TypingRecorder;
use crate::typing_run::FrameKeyboard;

/// The window of the keystrokes-per-minute rate.
const KPM_WINDOW_MS: u64 = 60_000;

/// The keyboard recorded events are of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordTarget {
    pub uid: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub product_name: String,
}

impl RecordTarget {
    fn to_value(&self) -> Value {
        let mut object = Object::new();
        object.insert("uid", Value::from(self.uid.as_str()));
        object.insert("vendorId", Value::Number(f64::from(self.vendor_id)));
        object.insert("productId", Value::Number(f64::from(self.product_id)));
        object.insert("productName", Value::from(self.product_name.as_str()));
        Value::Object(object)
    }
}

/// The keystrokes of one record session.
#[derive(Debug, Default)]
pub struct KeystrokeCounter {
    count: u64,
    times: VecDeque<u64>,
}

impl KeystrokeCounter {
    fn prune(&mut self, now_ms: u64) {
        let cutoff = now_ms.saturating_sub(KPM_WINDOW_MS);
        while self.times.front().is_some_and(|&t| t < cutoff) {
            self.times.pop_front();
        }
    }

    pub fn increment(&mut self, now_ms: u64) {
        self.count += 1;
        self.times.push_back(now_ms);
        self.prune(now_ms);
    }

    pub fn count(&self) -> u64 {
        self.count
    }

    /// The keystrokes of the last 60 seconds.
    pub fn kpm(&mut self, now_ms: u64) -> u64 {
        self.prune(now_ms);
        self.times.len() as u64
    }

    pub fn reset(&mut self) {
        self.count = 0;
        self.times.clear();
    }
}

struct Hooks<'a> {
    recorder: &'a dyn TypingRecorder,
    keyboard: Option<&'a Arc<Value>>,
    counter: &'a mut KeystrokeCounter,
    now_ms: u64,
}

impl AnalyticsHooks for Hooks<'_> {
    /// The keyboard the press was made on.
    type Prepared = Arc<Value>;

    fn prepare(&mut self, kind: KeystrokeKind, _window_focused: bool) -> Option<Arc<Value>> {
        let keyboard = self.keyboard?.clone();
        if kind == KeystrokeKind::Matrix {
            self.counter.increment(self.now_ms);
        }
        Some(keyboard)
    }

    fn emit(&mut self, keyboard: Arc<Value>, event: AnalyticsEvent) {
        let mut value = event.to_value();
        if let Value::Object(object) = &mut value {
            object.insert("keyboard", Value::clone(&keyboard));
        }
        self.recorder.event(value);
    }
}

/// What becomes of a frame's presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taking {
    /// Recorded, in the background.
    Ambient,
    /// Recorded, under a view that shows the layer indicator.
    View,
    /// Only noted as down.
    Note,
}

pub(crate) struct Recording {
    tracker: MatrixTracker<Arc<Value>>,
    /// The state of no typing test run, which the tracker takes.
    idle: TypingTestState,
    config: TypingTestConfig,
    target: Option<(RecordTarget, Arc<Value>)>,
    pub(crate) counter: KeystrokeCounter,
    pub(crate) base_layer: u32,
    /// The keys of the last frame.
    pressed: BTreeSet<MatrixKey>,
}

impl Recording {
    pub(crate) fn new() -> Self {
        let words = WordsForConfig::default();
        Self {
            tracker: MatrixTracker::new(),
            idle: TypingTestState::fresh(words, RunStatus::Waiting, None, String::new()),
            config: TypingTestConfig::default(),
            target: None,
            counter: KeystrokeCounter::default(),
            base_layer: 0,
            pressed: BTreeSet::new(),
        }
    }

    pub(crate) fn target(&self) -> Option<&RecordTarget> {
        self.target.as_ref().map(|(target, _)| target)
    }

    /// Turns recording on or off. Turning it off, or to another keyboard,
    /// emits what is queued and flushes the keyboard recorded until now.
    /// Returns whether anything changed.
    pub(crate) fn set_target(
        &mut self,
        target: Option<RecordTarget>,
        recorder: &dyn TypingRecorder,
        now_ms: u64,
    ) -> bool {
        if self.target() == target.as_ref() {
            return false;
        }
        self.reset(recorder, now_ms);
        match self.target.take() {
            Some((old, _)) => recorder.flush(&old.uid),
            None => self.counter.reset(),
        }
        self.target = target.map(|t| {
            let value = Arc::new(t.to_value());
            (t, value)
        });
        true
    }

    /// Forgets the held keys, when recording is turned or the keyboard left.
    /// Queued presses are emitted, pending ones as holds.
    pub(crate) fn reset(&mut self, recorder: &dyn TypingRecorder, now_ms: u64) {
        let keyboard = self.target.as_ref().map(|(_, value)| value);
        let mut hooks = Hooks { recorder, keyboard, counter: &mut self.counter, now_ms };
        self.tracker.reset(&mut hooks);
        self.pressed.clear();
    }

    /// Resolves the held keys against `keyboard`'s keymap from now on,
    /// without taking them as pressed anew. What was queued was pressed under
    /// the keymap before and is emitted.
    pub(crate) fn reprime(
        &mut self,
        keyboard: &FrameKeyboard<'_>,
        recorder: &dyn TypingRecorder,
        now_ms: u64,
    ) {
        let pressed = std::mem::take(&mut self.pressed);
        self.reset(recorder, now_ms);
        self.frame(&pressed, keyboard, Taking::Note, recorder, now_ms);
    }

    /// Takes `pressed` as the keys down now without recording any change
    /// from the frame before: what happened in between was not seen. Presses
    /// seen before are emitted.
    pub(crate) fn rebase(
        &mut self,
        pressed: &BTreeSet<MatrixKey>,
        keyboard: &FrameKeyboard<'_>,
        recorder: &dyn TypingRecorder,
        now_ms: u64,
    ) {
        self.reset(recorder, now_ms);
        self.frame(pressed, keyboard, Taking::Note, recorder, now_ms);
    }

    /// One polled frame.
    pub(crate) fn frame(
        &mut self,
        pressed: &BTreeSet<MatrixKey>,
        keyboard: &FrameKeyboard<'_>,
        taking: Taking,
        recorder: &dyn TypingRecorder,
        now_ms: u64,
    ) {
        let &FrameKeyboard { keymap, keycodes, tapping_term_ms } = keyboard;
        let ambient = taking != Taking::View;
        let frame = MatrixFrame { pressed, keymap, keycodes, now_ms: now_ms as f64, ambient };
        let run = FrameRun {
            state: &self.idle,
            config: &self.config,
            language: "",
            base_layer: self.base_layer,
            window_focused: false,
            tapping_term_ms,
        };
        // With no keyboard to record for, the presses are noted and dropped.
        let target = self.target.as_ref().map(|(_, value)| value).filter(|_| taking != Taking::Note);
        let mut hooks = Hooks { recorder, keyboard: target, counter: &mut self.counter, now_ms };
        self.tracker.process_frame(&frame, &run, &mut hooks);
        self.pressed.clone_from(pressed);
    }

    /// When the next pending tap-hold press becomes a hold.
    pub(crate) fn next_deadline(&self) -> Option<u64> {
        self.tracker.next_deadline().map(|t| t.ceil() as u64)
    }

    pub(crate) fn expire(&mut self, recorder: &dyn TypingRecorder, now_ms: u64) {
        let keyboard = self.target.as_ref().map(|(_, value)| value);
        let mut hooks = Hooks { recorder, keyboard, counter: &mut self.counter, now_ms };
        self.tracker.expire(now_ms as f64, &mut hooks);
    }

    /// The layer the indicator shows.
    pub(crate) fn active_layer(&self) -> u32 {
        self.tracker.effective_layer()
    }

    pub(crate) fn set_base_layer(&mut self, layer: u32) {
        self.base_layer = layer;
        self.tracker.apply_base_layer(layer);
    }
}
