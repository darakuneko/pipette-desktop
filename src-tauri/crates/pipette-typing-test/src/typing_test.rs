// SPDX-License-Identifier: GPL-2.0-or-later
//! The run of one typing test view (`useTypingTest`), which takes key,
//! composition, matrix and timer events. [`crate::host::TypingTestHost`]
//! drives it and records what it is given.
//!
//! Word sources are loaded by the application: an event that needs one that
//! is not loaded answers [`Load::Needs`]; load it into the library and give
//! the [`PendingRun`] back ([`crate::host::Event::Loaded`]).

use std::sync::Arc;

use pipette_js_json::JsString;

use crate::analytics::{AnalyticsEvent, AnalyticsHooks, CharContext, KeystrokeKind};
use crate::config::{DEFAULT_LANGUAGE, Mode, RomajiCaseStyle, TypingTestConfig};
use crate::expected_char::{
    derive_expected_char, derive_kana_correct_override, derive_mistake_key, keystroke_word_index,
};
use crate::js;
use crate::kana_input::{
    KanaGuide, KanaUnit, build_kana_guide_progress, build_kana_words_table, is_kana_input_active,
    process_kana_key,
};
use crate::key::KeyEvent;
use crate::matrix::tracker::{FrameRun, MatrixFrame, MatrixTracker};
use crate::memory::{TypingTestMemory, build_memory_snapshot, build_restored_state};
use crate::metrics::{TypingTestMetrics, metrics, tick};
use crate::romaji::input::{
    RomajiGuide, build_romaji_guide_progress, build_romaji_words_table, carry_romaji_fields, cased_word,
    hold_current_matcher, is_romaji_input_active, process_romaji_key, romaji_detail,
};
use crate::run_state::{Now, RunContext, RunStatus, TypingTestState, is_submit_key};
use crate::weak_spot::profile::{
    MistakeProfiles, WeakSpotGateInfo, effective_weak_spot_input_method, weak_spot_bias_profile,
    weak_spot_gate,
};
use crate::words::library::{ReadTicket, TextLibrary};
use crate::words::supply::create_words_for_config;
use crate::words::weighting::WeakSpotBiasProfile;

pub const COUNTDOWN_MS: f64 = 3000.0;
pub const DEFAULT_TAPPING_TERM_MS: f64 = 200.0;

/// What an event is given from outside.
pub(crate) struct Env<'a> {
    pub run: RunContext<'a>,
    pub profiles: &'a mut dyn MistakeProfiles,
}

/// A word source to load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resource {
    /// A word list (`lang_get`).
    Language(String),
    /// A tatoeba sentence pack (`lang_get` of the tatoeba provider).
    TatoebaPack(String),
    /// An imported text (`typing_test_text_store_get`).
    FileImport(String),
}

#[derive(Debug, Clone)]
enum PendingKind {
    Start { profile: Option<WeakSpotBiasProfile>, status: RunStatus },
    Restore { memory: Box<TypingTestMemory>, resume: bool },
}

/// A run waiting for its word source.
#[derive(Debug, Clone)]
pub struct PendingRun {
    pub resource: Resource,
    /// Taken as the resource was asked for: give it to
    /// [`TextLibrary::insert_file_import`] with what was read.
    pub ticket: ReadTicket,
    seq: u64,
    /// Set for a language change, which shows as loading.
    language_seq: Option<u64>,
    config: TypingTestConfig,
    language: String,
    kind: PendingKind,
}

#[derive(Debug, Clone, Default)]
pub enum Load {
    #[default]
    Done,
    Needs(Box<PendingRun>),
    /// A paused test could not be restored: its text is gone.
    Failed,
    /// A newer run, language or config replaced the one asked for; nothing
    /// was done, and a paused test is still to be kept.
    Superseded,
}

/// The guide table last built; `None` in it when the input method has none.
type GuideCache<T> = Option<GuideTable<Option<Arc<T>>>>;

struct GuideTable<T> {
    run_id: String,
    word_count: usize,
    config: TypingTestConfig,
    language: String,
    table: T,
}

impl<T> GuideTable<T> {
    fn is_for(&self, state: &TypingTestState, config: &TypingTestConfig, language: &str) -> bool {
        self.run_id == state.run_id
            && self.word_count == state.words.len()
            && self.config == *config
            && self.language == language
    }
}

/// The typing test of one view. `P` is what the analytics hooks keep with a
/// keystroke.
pub(crate) struct TypingTest<P> {
    config: TypingTestConfig,
    language: String,
    language_loading: bool,
    base_layer: u32,
    window_focused: bool,
    tapping_term_ms: f64,
    state: TypingTestState,
    seq: u64,
    language_seq: u64,
    matrix: MatrixTracker<P>,
    romaji_table: GuideCache<[JsString]>,
    kana_table: GuideCache<[Vec<KanaUnit>]>,
    /// Option typing a character is not a shortcut: the macOS keyboard.
    option_types: bool,
}

/// The weak tokens a run of `config` would sample toward.
fn bias_profile(config: &TypingTestConfig, language: &str, env: &mut Env<'_>) -> Option<WeakSpotBiasProfile> {
    weak_spot_bias_profile(config, language, env.profiles, env.run.now.wall_ms)
}

/// Whether only the weak spot settings changed, while the training is off:
/// that cannot change the words, so the run goes on.
fn is_only_weak_spot_tuning_change(prev: &TypingTestConfig, next: &TypingTestConfig) -> bool {
    if !prev.has_weak_spot_fields() || !next.has_weak_spot_fields() {
        return false;
    }
    if prev.weak_spot_training_mode == Some(true) || next.weak_spot_training_mode == Some(true) {
        return false;
    }
    let same_rest = TypingTestConfig { weak_spot: None, weak_spot_training_mode: None, ..prev.clone() }
        == TypingTestConfig { weak_spot: None, weak_spot_training_mode: None, ..next.clone() };
    // An unchanged config restarts: callers rely on the new run.
    same_rest && prev.weak_spot != next.weak_spot
}

/// The word source a run of `config` needs and does not have.
fn missing_resource(config: &TypingTestConfig, language: &str, library: &TextLibrary) -> Option<Resource> {
    match &config.mode {
        Mode::Quote { .. } => None,
        Mode::FileImport { text_id } => {
            library.file_import(text_id).is_none().then(|| Resource::FileImport(text_id.clone()))
        }
        Mode::Tatoeba { language, .. } => {
            library.tatoeba_pack(language).is_none().then(|| Resource::TatoebaPack(language.clone()))
        }
        Mode::Words { .. } | Mode::Time { .. } => {
            library.language(language).is_none().then(|| Resource::Language(language.to_owned()))
        }
    }
}

impl<P: Clone> TypingTest<P> {
    /// A test with a first run from what is loaded (`createInitialState`).
    pub fn new(config: TypingTestConfig, language: &str, env: &mut Env<'_>) -> Self {
        let profile = bias_profile(&config, language, env);
        let run_id = env.run.entropy.run_id();
        let words =
            create_words_for_config(&config, language, profile.as_ref(), env.run.library, env.run.entropy)
                .unwrap_or_default();
        Self {
            state: TypingTestState::fresh(words, RunStatus::Waiting, profile, run_id),
            config,
            language: language.to_owned(),
            language_loading: false,
            base_layer: 0,
            window_focused: true,
            tapping_term_ms: DEFAULT_TAPPING_TERM_MS,
            seq: 0,
            language_seq: 0,
            matrix: MatrixTracker::default(),
            romaji_table: None,
            kana_table: None,
            option_types: cfg!(target_os = "macos"),
        }
    }

    pub fn state(&self) -> &TypingTestState {
        &self.state
    }

    pub fn config(&self) -> &TypingTestConfig {
        &self.config
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    pub fn is_language_loading(&self) -> bool {
        self.language_loading
    }

    pub fn base_layer(&self) -> u32 {
        self.base_layer
    }

    /// The layer the keyboard indicator shows.
    pub fn effective_layer(&self) -> u32 {
        self.matrix.effective_layer()
    }

    pub fn window_focused(&self) -> bool {
        self.window_focused
    }

    pub fn set_window_focused(&mut self, focused: bool) {
        self.window_focused = focused;
    }

    /// Whether Option alone can type a character, as on macOS (the default
    /// there).
    pub fn set_option_types_characters(&mut self, types: bool) {
        self.option_types = types;
    }

    pub fn set_tapping_term_ms(&mut self, term: Option<f64>) {
        self.tapping_term_ms = term.unwrap_or(DEFAULT_TAPPING_TERM_MS);
    }

    pub fn metrics(&self, now_ms: f64) -> TypingTestMetrics {
        metrics(&self.state, &self.config, now_ms)
    }

    pub fn tick(&mut self, now: Now) {
        self.state.take_out_gap(&self.config, now);
        tick(&mut self.state, &self.config, now.monotonic_ms);
    }

    pub fn finish_countdown(&mut self) {
        if self.state.status == RunStatus::Countdown {
            self.state.status = RunStatus::Waiting;
        }
    }

    // --- Starting runs ---

    fn start(&mut self, status: RunStatus, language_seq: Option<u64>, env: &mut Env<'_>) -> Load {
        let kind = PendingKind::Start { profile: bias_profile(&self.config, &self.language, env), status };
        let missing = missing_resource(&self.config, &self.language, env.run.library);
        let pending = PendingRun {
            resource: missing.clone().unwrap_or_else(|| Resource::Language(self.language.clone())),
            ticket: env.run.library.read_ticket(),
            seq: self.seq,
            language_seq,
            config: self.config.clone(),
            language: self.language.clone(),
            kind,
        };
        match missing {
            Some(_) => Load::Needs(Box::new(pending)),
            None => self.complete(pending, env),
        }
    }

    pub fn restart(&mut self, env: &mut Env<'_>) -> Load {
        self.seq += 1;
        self.start(RunStatus::Waiting, None, env)
    }

    pub fn restart_with_countdown(&mut self, env: &mut Env<'_>) -> Load {
        self.seq += 1;
        self.start(RunStatus::Countdown, None, env)
    }

    pub fn set_config(&mut self, config: TypingTestConfig, env: &mut Env<'_>) -> Load {
        let unaffected = is_only_weak_spot_tuning_change(&self.config, &config);
        self.config = config;
        if unaffected {
            return Load::Done;
        }
        self.restart(env)
    }

    /// Changes the word language. When loading it fails, call
    /// [`Self::load_failed`], which goes back to english.
    pub fn set_language(&mut self, language: &str, env: &mut Env<'_>) -> Load {
        self.language = language.to_owned();
        self.seq += 1;
        self.language_seq += 1;
        self.language_loading = true;
        let language_seq = Some(self.language_seq);
        if env.run.library.language(language).is_some() {
            return self.start(RunStatus::Waiting, language_seq, env);
        }
        let profile = bias_profile(&self.config, &self.language, env);
        Load::Needs(Box::new(PendingRun {
            resource: Resource::Language(language.to_owned()),
            ticket: env.run.library.read_ticket(),
            seq: self.seq,
            language_seq,
            config: self.config.clone(),
            language: self.language.clone(),
            kind: PendingKind::Start { profile, status: RunStatus::Waiting },
        }))
    }

    pub fn set_base_layer(&mut self, layer: u32, env: &mut Env<'_>) -> Load {
        self.base_layer = layer;
        self.matrix.apply_base_layer(layer);
        self.restart(env)
    }

    /// Loads a paused test and restores its progress: running when
    /// `resume`, else paused until confirmed.
    pub fn restore_state(&mut self, memory: TypingTestMemory, resume: bool, env: &mut Env<'_>) -> Load {
        // The paused run goes on with the Japanese input choices of its text:
        // those of the config in force, carried over if that is of another.
        if !matches!(&self.config.mode, Mode::FileImport { text_id } if *text_id == memory.text_id) {
            let mut config = TypingTestConfig::new(Mode::FileImport { text_id: memory.text_id.clone() });
            carry_romaji_fields(&self.config, &mut config);
            self.config = config;
        }
        self.seq += 1;
        let pending = PendingRun {
            resource: Resource::FileImport(memory.text_id.clone()),
            ticket: env.run.library.read_ticket(),
            seq: self.seq,
            language_seq: None,
            config: self.config.clone(),
            language: self.language.clone(),
            kind: PendingKind::Restore { memory: Box::new(memory), resume },
        };
        if missing_resource(&self.config, &self.language, env.run.library).is_some() {
            return Load::Needs(Box::new(pending));
        }
        self.complete(pending, env)
    }

    /// Goes on with a run once its word source was tried. A source that is
    /// still missing counts as unreadable: english words for a word list,
    /// no words otherwise.
    pub fn resume_load(&mut self, pending: PendingRun, env: &mut Env<'_>) -> Load {
        let ticket = env.run.library.read_ticket();
        // The texts changed while this one was read, so it was not kept.
        if pending.seq == self.seq
            && pending.ticket != ticket
            && missing_resource(&pending.config, &pending.language, env.run.library).is_some()
        {
            return Load::Needs(Box::new(PendingRun { ticket, ..pending }));
        }
        if pending.seq == self.seq
            && matches!(pending.kind, PendingKind::Start { .. })
            && let Some(resource) = missing_resource(&pending.config, &pending.language, env.run.library)
            && resource != pending.resource
        {
            // The word list of a new language is in; its run needs more.
            return Load::Needs(Box::new(PendingRun { resource, ..pending }));
        }
        self.complete(pending, env)
    }

    /// Loading a word source failed with an error. For a language change the
    /// test goes back to english; other runs stay as they are.
    pub fn load_failed(&mut self, pending: PendingRun, env: &mut Env<'_>) -> Load {
        let current = pending.seq == self.seq;
        let answer = if current { Load::Done } else { Load::Superseded };
        let Some(language_seq) = pending.language_seq else { return answer };
        if current {
            self.language = DEFAULT_LANGUAGE.to_owned();
            let profile = bias_profile(&self.config, DEFAULT_LANGUAGE, env);
            if let Ok(state) = TypingTestState::create(
                &self.config,
                DEFAULT_LANGUAGE,
                RunStatus::Waiting,
                profile,
                &mut env.run,
            ) {
                self.state = state;
            }
        }
        self.end_language_load(Some(language_seq));
        answer
    }

    fn end_language_load(&mut self, language_seq: Option<u64>) {
        if language_seq == Some(self.language_seq) {
            self.language_loading = false;
        }
    }

    fn complete(&mut self, pending: PendingRun, env: &mut Env<'_>) -> Load {
        let PendingRun { ticket, seq, language_seq, config, language, kind, .. } = pending;
        let mut result = Load::Done;
        if seq == self.seq {
            match kind {
                PendingKind::Start { profile, status } => {
                    match TypingTestState::create(&config, &language, status, profile, &mut env.run) {
                        Ok(state) => self.state = state,
                        // An empty word list: a language change falls back to
                        // english.
                        Err(_) if language_seq.is_some() => {
                            let pending = PendingRun {
                                resource: Resource::Language(language.clone()),
                                ticket,
                                seq,
                                language_seq,
                                config,
                                language,
                                kind: PendingKind::Start { profile: None, status },
                            };
                            return self.load_failed(pending, env);
                        }
                        Err(_) => {}
                    }
                }
                PendingKind::Restore { memory, resume } => {
                    let words =
                        create_words_for_config(&config, &language, None, env.run.library, env.run.entropy)
                            .unwrap_or_default();
                    if words.words.is_empty() {
                        result = Load::Failed;
                    } else {
                        let entropy = &mut *env.run.entropy;
                        let now = env.run.now;
                        self.state = build_restored_state(&memory, resume, words, now, || entropy.run_id());
                    }
                }
            }
        } else {
            result = Load::Superseded;
        }
        self.end_language_load(language_seq);
        result
    }

    // --- Memory mode ---

    /// The snapshot to persist for an imported text's test.
    pub fn capture_memory(&self, now: Now) -> Option<TypingTestMemory> {
        let mut state = self.state.clone();
        state.take_out_gap(&self.config, now);
        build_memory_snapshot(&state, &self.config, now)
    }

    /// Stops input and freezes the time of a running test.
    pub fn pause(&mut self, now: Now) {
        if self.state.status == RunStatus::Running {
            self.state.take_out_gap(&self.config, now);
            self.state.status = RunStatus::Paused;
            self.state.end_time = Some(now.monotonic_ms);
        }
    }

    // --- Input ---

    fn accepts_input(&self) -> bool {
        matches!(self.state.status, RunStatus::Waiting | RunStatus::Running)
    }

    /// A key press in the test window.
    pub fn process_key<H: AnalyticsHooks<Prepared = P>>(
        &mut self,
        event: &KeyEvent,
        hooks: &mut H,
        env: &mut Env<'_>,
    ) {
        if !self.window_focused || event.meta {
            return;
        }
        let key = event.key.as_str();
        let single = key.encode_utf16().count() == 1;
        // Modifier combinations are shortcuts, but AltGr (Ctrl+Alt) types
        // characters, as Option does on macOS, which has no AltGr.
        let types = event.alt && event.ctrl != self.option_types;
        if ((event.ctrl || event.alt) && !(single && types)) || matches!(key, "Dead" | "Unidentified") {
            return;
        }
        let counts_as_keystroke = single || key == "Backspace";
        if counts_as_keystroke && let Some(prepared) = hooks.prepare(KeystrokeKind::Char, self.window_focused)
        {
            // Attributed before this key advances the run. A repeat is not
            // joined to a press.
            if !event.repeat {
                self.note_char(event, hooks);
            }
            let event =
                AnalyticsEvent::Char { key: key.into(), ts: env.run.now.monotonic_ms, repeat: event.repeat };
            hooks.emit(prepared, event);
        }

        if !self.accepts_input() {
            return;
        }
        self.state.take_out_gap(&self.config, env.run.now);
        let state = &mut self.state;
        // A rejected key counts too: it is retyping cost.
        if counts_as_keystroke {
            state.total_keystrokes += 1.0;
        }
        let capable = Some(state.romaji_capable);
        if is_romaji_input_active(&self.config, &self.language, capable) {
            process_romaji_key(state, key, &self.config, &self.language, &mut env.run);
        } else if is_kana_input_active(&self.config, &self.language, capable) {
            process_kana_key(state, key, event.code, event.shift, &self.config, &self.language, &mut env.run);
        } else {
            self.process_verbatim_key(key, env);
        }
    }

    fn note_char<H: AnalyticsHooks<Prepared = P>>(&self, event: &KeyEvent, hooks: &mut H) {
        let (state, config, language) = (&self.state, &self.config, self.language.as_str());
        let key = Some(event.key.as_str());
        let expected = || derive_expected_char(state, config, language, key);
        let mistake = || derive_mistake_key(state, config, language, key);
        let correct =
            || derive_kana_correct_override(state, config, language, &event.key, event.code, event.shift);
        hooks.note_char_context(CharContext {
            run_id: &state.run_id,
            word_index: keystroke_word_index(state, config, language, &event.key),
            expected_char: &expected,
            mistake_key: &mistake,
            window_focused: self.window_focused,
            correct: &correct,
        });
    }

    fn start_typing(&mut self, now: Now) {
        if self.state.status == RunStatus::Waiting {
            self.state.status = RunStatus::Running;
            self.state.start_clock(now, 0.0);
        }
    }

    fn process_verbatim_key(&mut self, key: &str, env: &mut Env<'_>) {
        // At a line end Enter submits, elsewhere Space; the other key does
        // nothing.
        if is_submit_key(key) || key == "Enter" {
            if self.state.status == RunStatus::Waiting {
                self.start_typing(env.run.now);
                return;
            }
            let expects_enter = self.state.line_breaks.contains(&self.state.current_word_index);
            if (key == "Enter") == expects_enter {
                self.state.handle_space(&self.config, &self.language, &mut env.run);
            }
        } else if key == "Backspace" {
            if self.state.status != RunStatus::Waiting {
                self.state.handle_backspace();
            }
        } else if key.encode_utf16().count() == 1 {
            self.start_typing(env.run.now);
            self.state.handle_char(&key.into());
            if !self.config.is_time_bounded() {
                self.state.try_finish_last_word(env.run.now.monotonic_ms);
            }
        }
    }

    // --- Composition ---

    /// Composing keys never arrive as key presses, so the keystroke count of
    /// the run cannot be used any more.
    pub fn process_composition_start(&mut self) {
        if self.accepts_input() {
            self.state.kspc_uncomputable = true;
            self.state.composition_text = "".into();
        }
    }

    pub fn process_composition_update(&mut self, data: &JsString) {
        if self.accepts_input() {
            self.state.composition_text = data.clone();
        }
    }

    /// The committed text. Romaji and kana input judge keys and ignore it;
    /// verbatim input appends it.
    pub fn process_composition_end(&mut self, data: &JsString, env: &mut Env<'_>) {
        if !self.accepts_input() {
            return;
        }
        self.state.take_out_gap(&self.config, env.run.now);
        self.state.kspc_uncomputable = true;
        let capable = Some(self.state.romaji_capable);
        if is_romaji_input_active(&self.config, &self.language, capable) {
            return;
        }
        if is_kana_input_active(&self.config, &self.language, capable) {
            self.state.composition_text = "".into();
            return;
        }
        if data.is_empty() {
            self.state.composition_text = "".into();
            return;
        }
        self.start_typing(env.run.now);
        self.state.current_input = js::concat(&self.state.current_input, data);
        self.state.composition_text = "".into();
        if !self.config.is_time_bounded() {
            self.state.try_finish_last_word(env.run.now.monotonic_ms);
        }
    }

    /// Text committed without a composition (a dead key or an input method
    /// on Linux). One code unit counts as a key; longer text takes the
    /// composition route. Romaji and kana input judge keys only.
    pub fn process_inserted_text<H: AnalyticsHooks<Prepared = P>>(
        &mut self,
        text: &JsString,
        hooks: &mut H,
        env: &mut Env<'_>,
    ) {
        let capable = Some(self.state.romaji_capable);
        if is_romaji_input_active(&self.config, &self.language, capable)
            || is_kana_input_active(&self.config, &self.language, capable)
        {
            return;
        }
        match text.as_str() {
            Some(key) if js::len(text) == 1 => self.process_key(&KeyEvent::new(key), hooks, env),
            _ => self.process_composition_end(text, env),
        }
    }

    // --- Guides and gate ---

    /// The romaji guide, `None` when romaji input does not judge the run or
    /// no word is left.
    pub fn romaji_guide(&mut self) -> Option<RomajiGuide> {
        let fresh = |t: &GuideTable<_>| t.is_for(&self.state, &self.config, &self.language);
        if !self.romaji_table.as_ref().is_some_and(fresh) {
            self.romaji_table = Some(GuideTable {
                run_id: self.state.run_id.clone(),
                word_count: self.state.words.len(),
                config: self.config.clone(),
                language: self.language.clone(),
                table: build_romaji_words_table(&self.config, &self.language, &self.state).map(|words| {
                    match romaji_detail(&self.config).and_then(|d| d.case_style) {
                        None | Some(RomajiCaseStyle::Lower) => words,
                        style => words.iter().map(|w| cased_word(w, style)).collect(),
                    }
                }),
            });
        }
        let words = self.romaji_table.as_ref()?.table.clone()?;
        hold_current_matcher(&mut self.state, &self.config);
        let progress = build_romaji_guide_progress(&self.config, &self.language, &self.state)?;
        let style = romaji_detail(&self.config).and_then(|d| d.case_style);
        Some(RomajiGuide::new(progress, words, style))
    }

    /// The kana guide, under the same conditions for kana input.
    pub fn kana_guide(&mut self) -> Option<KanaGuide> {
        let fresh = |t: &GuideTable<_>| t.is_for(&self.state, &self.config, &self.language);
        if !self.kana_table.as_ref().is_some_and(fresh) {
            self.kana_table = Some(GuideTable {
                run_id: self.state.run_id.clone(),
                word_count: self.state.words.len(),
                config: self.config.clone(),
                language: self.language.clone(),
                table: build_kana_words_table(&self.config, &self.language, &self.state),
            });
        }
        let table = self.kana_table.as_ref()?.table.clone()?;
        let progress = build_kana_guide_progress(&self.config, &self.language, &self.state, Some(&table))?;
        Some(KanaGuide::new(progress, table))
    }

    /// What the Weak Spot toggle shows for the current config and language,
    /// whatever the running run sampled from.
    pub fn weak_spot_gate(&self, profiles: &mut dyn MistakeProfiles, now_ms: f64) -> WeakSpotGateInfo {
        weak_spot_gate(&self.config, &self.language, profiles, now_ms)
    }

    /// The input method the current config types with.
    pub fn input_method(&self) -> crate::words::weighting::WeakSpotInputMethod {
        effective_weak_spot_input_method(&self.config, &self.language)
    }

    // --- Matrix ---

    /// One poll of the key matrix.
    pub fn process_matrix_frame<H: AnalyticsHooks<Prepared = P>>(
        &mut self,
        frame: &MatrixFrame<'_>,
        hooks: &mut H,
    ) {
        let run = FrameRun {
            state: &self.state,
            config: &self.config,
            language: &self.language,
            base_layer: self.base_layer,
            window_focused: self.window_focused,
            tapping_term_ms: self.tapping_term_ms,
        };
        self.matrix.process_frame(frame, &run, hooks);
    }

    pub fn reset_matrix_press_tracking<H: AnalyticsHooks<Prepared = P>>(&mut self, hooks: &mut H) {
        self.matrix.reset(hooks);
    }

    pub fn next_matrix_deadline(&self) -> Option<f64> {
        self.matrix.next_deadline()
    }

    pub fn expire_matrix_deadlines<H: AnalyticsHooks<Prepared = P>>(&mut self, now_ms: f64, hooks: &mut H) {
        self.matrix.expire(now_ms, hooks);
    }

    /// Drops what waits in the matrix pipeline, on teardown.
    pub fn dispose(&mut self) {
        self.matrix.dispose();
    }
}
