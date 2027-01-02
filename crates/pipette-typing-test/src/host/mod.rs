// SPDX-License-Identifier: GPL-2.0-or-later
//! One typing test view as the application drives it: the run, what is
//! recorded of its keystrokes and the saving of its results, behind one call.
//! Give [`TypingTestHost::handle`] each thing that happens and do what its
//! [`Outcome`] says.
//!
//! The host has no timers and does no I/O. The application
//! - sends [`Event::CountdownDone`] [`COUNTDOWN_MS`] after a countdown starts,
//!   [`Event::Tick`] every second from the moment the status turns running,
//!   and [`Event::MatrixExpire`] after
//!   [`TypingTestHost::next_matrix_deadline_in`];
//! - sends the analytics events of an outcome in order, before those of the
//!   next one, and only then flushes;
//! - loads what [`Load::Needs`] asks into [`TypingTestHost::library_mut`] and
//!   sends [`Event::Loaded`].
//!
//! [`COUNTDOWN_MS`]: crate::typing_test::COUNTDOWN_MS

mod saver;
mod sink;

use std::collections::BTreeSet;
use std::sync::Arc;

use pipette_js_json::{JsString, Value};
use pipette_keycodes::KeycodeTable;

use crate::analytics::{AnalyticsEvent, AnalyticsHooks, KeystrokeKind};
use crate::config::TypingTestConfig;
use crate::entropy::Entropy;
use crate::kana_input::KanaGuide;
use crate::key::KeyEvent;
use crate::matrix::layers::{KeymapLookup, MatrixKey};
use crate::matrix::tracker::MatrixFrame;
use crate::memory::TypingTestMemory;
use crate::metrics::{TypingTestMetrics, is_time_up};
use crate::results::TypingTestResult;
use crate::romaji::input::RomajiGuide;
use crate::run_log::RunKeystrokeLog;
use crate::run_state::{Now, RunContext, RunStatus, TypingTestState};
use crate::typing_test::{Env, Load, PendingRun, TypingTest};
use crate::view_model::LineSnapshot;
use crate::weak_spot::profile::{
    MistakeProfile, MistakeProfileCache, MistakeProfiles, RunLogs, WeakSpotGateInfo,
};
use crate::weak_spot::settings::DetectionSettings;
use crate::words::library::TextLibrary;
use crate::words::weighting::WeakSpotInputMethod;

use saver::{NameAction, ResultSaver, SaveInput};
pub use sink::AnalyticsKeyboard;
use sink::{AnalyticsSink, PreparedContext, RecordingTags};

/// What a host starts with.
pub struct HostSetup {
    pub config: TypingTestConfig,
    pub language: String,
    pub library: TextLibrary,
    pub entropy: Box<dyn Entropy + Send>,
    /// The keyboard's saved results, newest first; `None` while not read.
    pub history: Option<Vec<TypingTestResult>>,
    /// The saved run logs, for Weak Spot Training.
    pub run_logs: RunLogs,
}

/// The switches around the test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostOptions {
    /// The view is the typing test, not only a typing view.
    pub typing_test_mode: bool,
    /// Nothing of the test is recorded or saved.
    pub view_only: bool,
    /// The REC toggle.
    pub recording_active: bool,
    /// Without the recording consent nothing is kept for a run log.
    pub consent_accepted: bool,
    /// Keep a result without a name; else it is only kept once named.
    pub save_unnamed: bool,
    /// Option alone types characters, as on macOS.
    pub option_types_characters: bool,
}

impl Default for HostOptions {
    fn default() -> Self {
        Self {
            typing_test_mode: true,
            view_only: false,
            recording_active: false,
            consent_accepted: false,
            save_unnamed: true,
            option_types_characters: cfg!(target_os = "macos"),
        }
    }
}

/// One poll of the key matrix.
pub struct MatrixPoll<'a> {
    pub pressed: &'a BTreeSet<MatrixKey>,
    pub keymap: &'a dyn KeymapLookup,
    pub keycodes: &'a KeycodeTable,
    /// The keyboard's setting; `None` for the default.
    pub tapping_term_ms: Option<f64>,
    /// A background poll outside the test view: the layer indicator is not
    /// updated.
    pub ambient: bool,
}

/// Everything that happens to the view.
pub enum Event<'a> {
    /// A key press in the window ([`KeyEvent::for_test`]).
    Key(KeyEvent),
    CompositionStart,
    CompositionUpdate(JsString),
    CompositionEnd(JsString),
    /// Text committed without a composition.
    InsertedText(JsString),

    Tick,
    CountdownDone,

    Matrix(MatrixPoll<'a>),
    /// A pending tap-hold press is due.
    MatrixExpire,
    /// Forgets the held keys, when the record toggle, the device or the
    /// keymap changes. Those of `held` stay down without being pressed anew.
    MatrixReset {
        held: Option<MatrixPoll<'a>>,
    },

    Restart {
        countdown: bool,
    },
    SetConfig(TypingTestConfig),
    SetLanguage(String),
    SetBaseLayer(u32),
    /// Pauses the run of an imported text, to be kept.
    Pause,
    /// Restores a paused test: running when `resume`, else paused.
    Restore {
        memory: TypingTestMemory,
        resume: bool,
    },
    /// What [`Load::Needs`] asked for was tried.
    Loaded(Box<PendingRun>),
    /// Loading it failed with an error.
    LoadFailed(Box<PendingRun>),

    /// Names the finished result.
    Name(String),

    Focus(bool),
    Options(HostOptions),
    /// The keyboard recorded for, with its keycodes.
    Keyboard(Option<(AnalyticsKeyboard, Arc<KeycodeTable>)>),
    History(Option<Vec<TypingTestResult>>),
    RunLogs(RunLogs),
    /// The lines the view shows the words in.
    Lines(Option<LineSnapshot>),
    /// The view goes away: what waits is dropped.
    Close,
}

/// What the application does after an event.
#[must_use]
#[derive(Debug, Default)]
pub struct Outcome {
    /// Send to the typing analytics, in order.
    pub events: Vec<Value>,
    /// REC keystrokes to count for the tray.
    pub rec_keystrokes: u32,
    pub load: Load,
    /// Add this result to the history.
    pub save_result: Option<TypingTestResult>,
    /// Rename the saved result of this date: `(date, name)`.
    pub rename: Option<(String, String)>,
    /// Store this log under the keyboard.
    pub save_log: Option<(String, RunKeystrokeLog)>,
    /// Flush the typing analytics of this keyboard, after the events are sent.
    pub flush_uid: Option<String>,
    /// Keep this paused test.
    pub save_memory: Option<TypingTestMemory>,
    /// A paused test kept before is obsolete.
    pub clear_memory: bool,
}

/// The weak spot profiles of the history the host was given.
#[derive(Default)]
struct Profiles {
    history: Option<Vec<TypingTestResult>>,
    run_logs: RunLogs,
    cache: MistakeProfileCache,
}

impl Profiles {
    fn history(&self) -> &[TypingTestResult] {
        self.history.as_deref().unwrap_or_default()
    }
}

impl MistakeProfiles for Profiles {
    fn mistake_profile(
        &mut self,
        language: &str,
        input_method: WeakSpotInputMethod,
        settings: &DetectionSettings,
        now_ms: f64,
    ) -> Option<MistakeProfile> {
        let history = self.history.as_deref()?;
        Some(self.cache.get(history, &self.run_logs, language, input_method, settings, now_ms))
    }
}

/// Takes no keystroke, so that keys already down are only noted as down.
struct Mute;

impl AnalyticsHooks for Mute {
    type Prepared = PreparedContext;

    fn prepare(&mut self, _kind: KeystrokeKind, _window_focused: bool) -> Option<PreparedContext> {
        None
    }

    fn emit(&mut self, _prepared: PreparedContext, _event: AnalyticsEvent) {}
}

/// What the test is given for an event, borrowed beside it.
macro_rules! env {
    ($host:expr, $now:expr) => {
        &mut Env {
            run: RunContext::new($now, &$host.library, &mut *$host.entropy),
            profiles: &mut $host.profiles,
        }
    };
}

/// The typing test of one view.
pub struct TypingTestHost {
    test: TypingTest<PreparedContext>,
    sink: AnalyticsSink,
    saver: ResultSaver,
    options: HostOptions,
    library: TextLibrary,
    entropy: Box<dyn Entropy + Send>,
    profiles: Profiles,
    lines: Option<LineSnapshot>,
    /// The id of the run the view opened with, which the user never started.
    pristine_run_id: String,
}

impl TypingTestHost {
    pub fn new(setup: HostSetup, now: Now) -> Self {
        let HostSetup { config, language, library, mut entropy, history, run_logs } = setup;
        let mut profiles = Profiles { history, run_logs, cache: MistakeProfileCache::new() };
        let mut env = Env { run: RunContext::new(now, &library, &mut *entropy), profiles: &mut profiles };
        let test = TypingTest::new(config, &language, &mut env);
        let pristine_run_id = test.state().run_id.clone();
        let mut host = Self {
            test,
            sink: AnalyticsSink::new(Arc::new(KeycodeTable::new(6))),
            saver: ResultSaver::default(),
            options: HostOptions::default(),
            library,
            entropy,
            profiles,
            lines: None,
            pristine_run_id,
        };
        host.update_tags();
        host
    }

    /// Takes in one event that happened at `now`.
    pub fn handle(&mut self, event: Event<'_>, now: Now) -> Outcome {
        let mut outcome = Outcome::default();
        self.sink.set_now(now);
        // A run whose time ran out ends before anything else reaches it, as
        // after the computer slept.
        if is_time_up(self.test.state(), self.test.config(), now.monotonic_ms) {
            self.test.tick(now);
            self.after_change(now, &mut outcome);
        }
        self.apply(event, now, &mut outcome);
        self.after_change(now, &mut outcome);
        outcome
    }

    fn apply(&mut self, event: Event<'_>, now: Now, outcome: &mut Outcome) {
        match event {
            Event::Key(key) => self.test.process_key(&key, &mut self.sink, env!(self, now)),
            Event::CompositionStart => self.test.process_composition_start(),
            Event::CompositionUpdate(data) => self.test.process_composition_update(&data),
            Event::CompositionEnd(data) => self.test.process_composition_end(&data, env!(self, now)),
            Event::InsertedText(text) => {
                self.test.process_inserted_text(&text, &mut self.sink, env!(self, now));
            }
            Event::Tick => self.test.tick(now),
            Event::CountdownDone => self.test.finish_countdown(),
            Event::Matrix(poll) => self.poll(&poll, now),
            Event::MatrixExpire => self.test.expire_matrix_deadlines(now.monotonic_ms, &mut self.sink),
            Event::MatrixReset { held } => {
                self.test.reset_matrix_press_tracking(&mut self.sink);
                if let Some(held) = held {
                    self.test.process_matrix_frame(&frame(&held, now), &mut Mute);
                }
            }
            Event::Restart { countdown: false } => outcome.load = self.test.restart(env!(self, now)),
            Event::Restart { countdown: true } => {
                outcome.load = self.test.restart_with_countdown(env!(self, now));
            }
            Event::SetConfig(config) => outcome.load = self.test.set_config(config, env!(self, now)),
            Event::SetLanguage(language) => {
                outcome.load = self.test.set_language(&language, env!(self, now));
            }
            Event::SetBaseLayer(layer) => {
                outcome.load = self.test.set_base_layer(layer, env!(self, now));
            }
            Event::Pause => self.pause(now, outcome),
            Event::Restore { memory, resume } => {
                outcome.load = self.test.restore_state(memory, resume, env!(self, now));
            }
            Event::Loaded(pending) => outcome.load = self.test.resume_load(*pending, env!(self, now)),
            Event::LoadFailed(pending) => {
                outcome.load = self.test.load_failed(*pending, env!(self, now));
            }
            Event::Name(name) => match self.saver.name_finished_result(&name) {
                NameAction::Nothing => {}
                NameAction::Save(result) => outcome.save_result = Some(result),
                NameAction::Rename { date, name } => outcome.rename = Some((date, name)),
            },
            Event::Focus(focused) => self.test.set_window_focused(focused),
            Event::Options(options) => {
                self.options = options;
                self.sink.set_consent(options.consent_accepted);
                self.test.set_option_types_characters(options.option_types_characters);
            }
            Event::Keyboard(keyboard) => match keyboard {
                Some((keyboard, keycodes)) => {
                    self.sink.set_keycodes(keycodes);
                    self.sink.set_keyboard(Some(keyboard));
                }
                None => self.sink.set_keyboard(None),
            },
            Event::History(history) => {
                self.profiles.history = history;
                self.profiles.cache.invalidate();
            }
            Event::RunLogs(logs) => {
                self.profiles.run_logs = logs;
                self.profiles.cache.invalidate();
            }
            Event::Lines(lines) => self.lines = lines,
            Event::Close => {
                self.test.dispose();
                self.sink.recorder().discard();
            }
        }
    }

    fn poll(&mut self, poll: &MatrixPoll<'_>, now: Now) {
        self.test.set_tapping_term_ms(poll.tapping_term_ms);
        self.test.process_matrix_frame(&frame(poll, now), &mut self.sink);
    }

    fn pause(&mut self, now: Now, outcome: &mut Outcome) {
        // A finished run has nothing to go on with.
        if self.test.state().status == RunStatus::Finished {
            return;
        }
        let Some(memory) = self.test.capture_memory(now) else { return };
        self.test.pause(now);
        // The pause breaks the run's timeline, so its log is not kept.
        self.sink.recorder().discard_run(&self.test.state().run_id);
        outcome.save_memory = Some(memory);
    }

    fn update_tags(&mut self) {
        let tags = RecordingTags {
            typing_test_mode: self.options.typing_test_mode,
            view_only: self.options.view_only,
            recording_active: self.options.recording_active,
            pristine_run_id: &self.pristine_run_id,
            state: self.test.state(),
            config: self.test.config(),
            language: self.test.language(),
        };
        self.sink.update_tags(&tags);
    }

    /// What follows every change: the tags of the next keystroke, the saving
    /// of a finished run, and the events collected.
    fn after_change(&mut self, now: Now, outcome: &mut Outcome) {
        // The log of a run that had a gap taken out is dropped, as on a pause.
        let state = self.test.state();
        if state.gapped {
            self.sink.recorder().discard_run(&state.run_id);
        }
        self.update_tags();
        let input = SaveInput {
            view_only: self.options.view_only,
            save_unnamed: self.options.save_unnamed,
            history: self.profiles.history(),
            line_snapshot: self.lines.as_ref(),
            now,
        };
        let saved = self.saver.on_state(&mut self.test, &mut self.sink, &input);
        outcome.save_result = saved.save_result.or(outcome.save_result.take());
        outcome.save_log = saved.save_log.or(outcome.save_log.take());
        outcome.flush_uid = saved.flush_uid.or(outcome.flush_uid.take());
        outcome.clear_memory |= saved.clear_memory;
        outcome.events.append(&mut self.sink.take_events());
        outcome.rec_keystrokes += self.sink.take_rec_keystrokes();
    }

    /// The saved results as the host knows them, newest first: those it was
    /// given and those it has asked to save since.
    pub fn history(&self) -> &[TypingTestResult] {
        self.profiles.history()
    }

    pub fn state(&self) -> &TypingTestState {
        self.test.state()
    }

    pub fn config(&self) -> &TypingTestConfig {
        self.test.config()
    }

    pub fn language(&self) -> &str {
        self.test.language()
    }

    pub fn options(&self) -> HostOptions {
        self.options
    }

    pub fn is_language_loading(&self) -> bool {
        self.test.is_language_loading()
    }

    pub fn window_focused(&self) -> bool {
        self.test.window_focused()
    }

    pub fn base_layer(&self) -> u32 {
        self.test.base_layer()
    }

    /// The layer the keyboard indicator shows.
    pub fn effective_layer(&self) -> u32 {
        self.test.effective_layer()
    }

    pub fn keyboard_uid(&self) -> Option<&str> {
        self.sink.keyboard_uid()
    }

    /// The figures of the run; `now_ms` is monotonic.
    pub fn metrics(&self, now_ms: f64) -> TypingTestMetrics {
        self.test.metrics(now_ms)
    }

    /// How long until [`Event::MatrixExpire`] is due; `now_ms` is monotonic.
    pub fn next_matrix_deadline_in(&self, now_ms: f64) -> Option<f64> {
        self.test.next_matrix_deadline().map(|at| crate::js::max(0.0, at - now_ms))
    }

    pub fn romaji_guide(&mut self) -> Option<RomajiGuide> {
        self.test.romaji_guide()
    }

    pub fn kana_guide(&mut self) -> Option<KanaGuide> {
        self.test.kana_guide()
    }

    /// What the Weak Spot toggle shows; `now` dates the decay of misses.
    pub fn weak_spot_gate(&mut self, now: Now) -> WeakSpotGateInfo {
        self.test.weak_spot_gate(&mut self.profiles, now.wall_ms)
    }

    /// The input method the current config types with.
    pub fn input_method(&self) -> WeakSpotInputMethod {
        self.test.input_method()
    }

    /// The finished run's result, for the completion screen.
    pub fn finished_result(&self) -> Option<&TypingTestResult> {
        self.saver.finished_result(self.profiles.history())
    }

    /// Whether the finished run's result waits for a name to be saved.
    pub fn holds_result(&self) -> bool {
        self.saver.holds_result()
    }

    /// The finished run's keystroke log, for the completion screen.
    pub fn last_finished_log(&self) -> Option<&RunKeystrokeLog> {
        self.saver.last_finished_log()
    }

    pub fn library(&self) -> &TextLibrary {
        &self.library
    }

    /// For what [`Load::Needs`] asks, and for dropping what has changed.
    pub fn library_mut(&mut self) -> &mut TextLibrary {
        &mut self.library
    }
}

fn frame<'a>(poll: &MatrixPoll<'a>, now: Now) -> MatrixFrame<'a> {
    MatrixFrame {
        pressed: poll.pressed,
        keymap: poll.keymap,
        keycodes: poll.keycodes,
        now_ms: now.monotonic_ms,
        ambient: poll.ambient,
    }
}
