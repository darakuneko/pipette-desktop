// SPDX-License-Identifier: GPL-2.0-or-later
//! Gates and tags the keystrokes of the test, feeds the run log recorder and
//! collects what to send to the typing analytics.

use std::sync::Arc;

use pipette_js_json::Value;
use pipette_keycodes::KeycodeTable;

use crate::analytics::{AnalyticsEvent, AnalyticsHooks, CharContext, KeystrokeKind, Registration};
use crate::config::{Mode, Quote, TypingTestConfig};
use crate::kana_input::is_kana_input_active;
use crate::results::material_label;
use crate::run_log::RunKeystrokeLog;
use crate::run_log::recorder::{FinishMeta, RecordContext, RunLogRecorder};
use crate::run_state::{Now, RunStatus, TypingTestState, WordResult};
use crate::value::ObjectBuilder;

/// The keyboard analytics events are recorded for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalyticsKeyboard {
    pub uid: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub product_name: String,
}

impl AnalyticsKeyboard {
    pub fn to_value(&self) -> Value {
        ObjectBuilder::new()
            .set("uid", self.uid.as_str())
            .number("vendorId", self.vendor_id.into())
            .number("productId", self.product_id.into())
            .set("productName", self.product_name.as_str())
            .build()
    }
}

/// The tags decided for a keystroke when it was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreparedContext {
    pub keyboard: AnalyticsKeyboard,
    /// The label of a running editor test, for the per-minute analytics.
    pub typing_test: Option<String>,
    /// The run log's label: set while running, and already while the run
    /// waits for its first key.
    pub run_log_test: Option<String>,
    pub run_id: Option<String>,
    /// Whether the per-minute analytics may have the event at all.
    pub per_minute: bool,
    pub window_focused: bool,
    pub kana_input: bool,
}

/// The label of the running test: the imported text's name, the sentence
/// pack of tatoeba, else `mode (language)`.
pub(crate) fn typing_test_analytics_label(
    config: &TypingTestConfig,
    language: &str,
    current_quote: Option<&Quote>,
) -> String {
    let language = match &config.mode {
        Mode::Tatoeba { language, .. } => language.as_str(),
        _ => language,
    };
    let source = current_quote.map(|q| q.source.to_string_lossy().into_owned());
    material_label(config.mode.as_str(), language, source.as_deref())
}

/// What the recording tags are computed from.
pub(crate) struct RecordingTags<'a> {
    pub typing_test_mode: bool,
    pub view_only: bool,
    /// The REC toggle.
    pub recording_active: bool,
    /// The run id of the test as the view opened: a waiting run with it was
    /// never started by the user.
    pub pristine_run_id: &'a str,
    pub state: &'a TypingTestState,
    pub config: &'a TypingTestConfig,
    pub language: &'a str,
}

/// The analytics hooks of the application.
pub(crate) struct AnalyticsSink {
    keycodes: Arc<KeycodeTable>,
    recorder: RunLogRecorder,
    keyboard: Option<AnalyticsKeyboard>,
    consent_accepted: bool,
    recording_active: bool,
    test_label: Option<String>,
    run_log_label: Option<String>,
    run_id: Option<String>,
    kana_input: bool,
    /// What to add to a keystroke's monotonic time for its date.
    wall_offset_ms: f64,
    events: Vec<Value>,
    rec_keystrokes: u32,
}

impl AnalyticsSink {
    pub fn new(keycodes: Arc<KeycodeTable>) -> Self {
        Self {
            keycodes,
            recorder: RunLogRecorder::new(),
            keyboard: None,
            consent_accepted: false,
            recording_active: false,
            test_label: None,
            run_log_label: None,
            run_id: None,
            kana_input: false,
            wall_offset_ms: 0.0,
            events: Vec::new(),
            rec_keystrokes: 0,
        }
    }

    pub fn recorder(&mut self) -> &mut RunLogRecorder {
        &mut self.recorder
    }

    pub fn keyboard_uid(&self) -> Option<&str> {
        self.keyboard.as_ref().map(|k| k.uid.as_str())
    }

    pub fn set_keycodes(&mut self, keycodes: Arc<KeycodeTable>) {
        self.keycodes = keycodes;
    }

    /// The clocks as the keystrokes that follow are read on.
    pub fn set_now(&mut self, now: Now) {
        self.wall_offset_ms = now.wall_offset_ms();
    }

    /// Another keyboard drops the run log buffer.
    pub fn set_keyboard(&mut self, keyboard: Option<AnalyticsKeyboard>) {
        if self.keyboard_uid() != keyboard.as_ref().map(|k| k.uid.as_str()) {
            self.recorder.discard();
        }
        self.keyboard = keyboard;
    }

    /// Without the recording consent nothing is buffered for a run log.
    pub fn set_consent(&mut self, accepted: bool) {
        self.consent_accepted = accepted;
        if !accepted {
            self.recorder.discard();
        }
    }

    /// Computes the tags from the run as it is now. Call after every change
    /// of the test, the mode or the REC toggle.
    pub fn update_tags(&mut self, tags: &RecordingTags<'_>) {
        self.recording_active = tags.recording_active;
        let editor_test = tags.typing_test_mode && !tags.view_only;
        let label = || {
            let quote = tags.state.current_quote.as_ref();
            typing_test_analytics_label(tags.config, tags.language, quote)
        };
        let running = tags.state.status == RunStatus::Running;
        // Only a running test is analytics material. The run log also takes
        // a started run that waits for its first key, or that key is lost.
        self.test_label = (editor_test && running).then(label);
        let armed = tags.state.status == RunStatus::Waiting && tags.state.run_id != tags.pristine_run_id;
        self.run_log_label = (editor_test && (running || armed)).then(label);
        self.run_id =
            (self.test_label.is_some() || self.run_log_label.is_some()).then(|| tags.state.run_id.clone());
        self.kana_input = is_kana_input_active(tags.config, tags.language, Some(tags.state.romaji_capable));
    }

    /// The events to send, oldest first.
    pub fn take_events(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.events)
    }

    /// The REC keystrokes counted since the last call, for the tray.
    pub fn take_rec_keystrokes(&mut self) -> u32 {
        std::mem::take(&mut self.rec_keystrokes)
    }

    fn run_log_context(&self, run_id: &str, window_focused: bool) -> RecordContext {
        let label = self.run_log_label.clone();
        RecordContext {
            run_id: label.as_ref().map(|_| run_id.to_owned()),
            typing_test_label: label,
            consent_accepted: self.consent_accepted,
            window_focused,
            kana_input: false,
        }
    }

    /// Saves the finished run's log when there is a keyboard to save it
    /// under; returns it for the application to store.
    pub fn finish_run_log(
        &mut self,
        word_results: &[WordResult],
        meta: FinishMeta,
    ) -> Option<RunKeystrokeLog> {
        let Some(uid) = self.keyboard_uid().filter(|uid| !uid.is_empty()).map(str::to_owned) else {
            self.recorder.discard();
            return None;
        };
        self.recorder.finish(word_results, &FinishMeta { uid, ..meta })
    }
}

impl AnalyticsHooks for AnalyticsSink {
    type Prepared = PreparedContext;

    fn prepare(&mut self, kind: KeystrokeKind, window_focused: bool) -> Option<PreparedContext> {
        let keyboard = self.keyboard.clone()?;
        let label = self.test_label.clone();
        let run_log_label = self.run_log_label.clone();
        let per_minute = self.recording_active || label.is_some();
        if !per_minute && run_log_label.is_none() {
            return None;
        }
        // The tray counts presses as they happen; test keys are not REC.
        if label.is_none() && kind == KeystrokeKind::Matrix && self.recording_active {
            self.rec_keystrokes += 1;
        }
        let run_id = (label.is_some() || run_log_label.is_some()).then(|| self.run_id.clone()).flatten();
        Some(PreparedContext {
            keyboard,
            typing_test: label,
            run_log_test: run_log_label,
            run_id,
            per_minute,
            window_focused,
            kana_input: self.kana_input,
        })
    }

    fn emit(&mut self, context: PreparedContext, event: AnalyticsEvent) {
        let record = RecordContext {
            typing_test_label: context.run_log_test,
            run_id: context.run_id.clone(),
            consent_accepted: self.consent_accepted,
            window_focused: context.window_focused,
            kana_input: context.kana_input,
        };
        self.recorder.record(&record, &event, &self.keycodes);
        if !context.per_minute {
            return;
        }
        let Value::Object(mut object) = dated(event, self.wall_offset_ms).to_value() else { return };
        object.insert("keyboard", context.keyboard.to_value());
        if let Some(label) = context.typing_test.filter(|l| !l.is_empty()) {
            object.insert("typingTest", Value::from(label));
            if let Some(run_id) = context.run_id {
                object.insert("runId", Value::from(run_id));
            }
        }
        self.events.push(Value::Object(object));
    }

    fn note_registration(&mut self, r: Registration<'_>) {
        let context = self.run_log_context(r.run_id, r.window_focused);
        self.recorder.note_registration(
            &context,
            r.row,
            r.col,
            r.ts,
            r.word_index,
            r.expected_char,
            r.mistake_key,
        );
    }

    fn note_char_context(&mut self, c: CharContext<'_>) {
        let context = self.run_log_context(c.run_id, c.window_focused);
        // Nothing is derived without a label.
        if context.typing_test_label.is_none() {
            return;
        }
        self.recorder.note_char_context(
            &context,
            c.word_index,
            (c.expected_char)(),
            (c.mistake_key)(),
            (c.correct)(),
        );
    }
}

/// The event with its time on the wall clock, as the analytics takes it.
fn dated(mut event: AnalyticsEvent, wall_offset_ms: f64) -> AnalyticsEvent {
    match &mut event {
        AnalyticsEvent::Char { ts, .. } | AnalyticsEvent::MatrixRelease { ts, .. } => *ts += wall_offset_ms,
        AnalyticsEvent::Matrix(press) => press.ts += wall_offset_ms,
    }
    event
}
