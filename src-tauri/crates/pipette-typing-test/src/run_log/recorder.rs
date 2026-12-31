// SPDX-License-Identifier: GPL-2.0-or-later
//! Buffers the keystrokes of one run and joins them with the characters they
//! typed.
//!
//! Only an editor test run with recording consent and window focus is ever
//! buffered, checked here on every call, and nothing is written before
//! [`RunLogRecorder::finish`].
//!
//! A matrix press has a position, a `char` event a character, and only their
//! order and times join them. Usually the char comes first (the matrix is
//! polled), so both directions wait in a short queue. Only presses that can
//! type a character wait, a key repeat never does, and what waits longer
//! than a few polls is dropped. A poll can miss a press, and some keys type
//! nothing the window sees: the dropping keeps that from shifting the
//! characters of the keystrokes that follow. A key held for its character
//! (Auto Shift sends it at the release) still waits while it is down. Typing
//! faster than the window allows can keep such a shift going until the next
//! short pause.
//!
//! A `char` event is never late, so it may start the buffer of a new run; a
//! matrix event can wait behind a tap-hold key and never does.

use std::collections::{HashMap, VecDeque};

use pipette_js_json::JsString;
use pipette_keycodes::KeycodeTable;

use crate::analytics::{AnalyticsEvent, MatrixAction, MatrixPress};
use crate::kana_input::is_kana_physical_position_keycode;
use crate::matrix::char_map::produces_char;
use crate::matrix::queue::MAX_TAP_HOLD_DEFER_MS;
use crate::run_log::{MAX_RUN_LOG_BYTES, MAX_RUN_LOG_EVENTS, RunKeystroke, RunKeystrokeLog, RunWord};
use crate::run_state::WordResult;

/// The most presses or chars that wait for their other half.
const MAX_PENDING_CHAR_CONFIRMATIONS: usize = 3;
/// The most releases that wait for their press.
const MAX_PARKED_RELEASES: usize = 4;
/// How far apart the two halves of a keystroke are seen: a few polls of the
/// matrix.
pub const PAIRING_WINDOW_MS: f64 = 60.0;
/// The longest a key is held before its character is sent.
const MAX_HELD_PAIRING_MS: f64 = MAX_TAP_HOLD_DEFER_MS;
/// A character seen this long after the release of its key was sent by it.
const RELEASE_SLACK_MS: f64 = 30.0;

/// The gate and tags of a call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordContext {
    /// The test's material label; `None` outside an editor test.
    pub typing_test_label: Option<String>,
    pub run_id: Option<String>,
    pub consent_accepted: bool,
    /// Focus when the keystroke was made.
    pub window_focused: bool,
    /// Kana input judges the run.
    pub kana_input: bool,
}

/// What [`RunLogRecorder::finish`] cannot know from the keystrokes.
#[derive(Debug, Clone, Default)]
pub struct FinishMeta {
    pub uid: String,
    /// The finishing run; a buffer of another run is not saved.
    pub run_id: String,
    /// On the clock of the keystrokes.
    pub started_at_ms: f64,
    /// What to add to that clock for the wall clock.
    pub wall_offset_ms: f64,
    pub duration_ms: f64,
    pub mode: String,
    pub language: String,
    pub char_correlation_unavailable: bool,
    pub romaji_input: bool,
    /// The word the run ended in without submitting, `(display, typed)`.
    pub in_flight_word: Option<(JsString, JsString)>,
    pub line_breaks: Option<Vec<usize>>,
}

/// A keystroke while its times are absolute.
#[derive(Debug, Clone)]
struct Buffered {
    stroke: RunKeystroke,
    word_index: usize,
    /// Becomes `mistake_key` only if the keystroke is judged wrong.
    mistake_candidate: Option<JsString>,
}

#[derive(Debug, Clone)]
struct Annotation {
    word_index: usize,
    expected_char: Option<JsString>,
    mistake_key: Option<JsString>,
    correct_override: Option<bool>,
}

#[derive(Debug, Clone, Copy)]
struct AwaitingChar {
    /// The keystroke waiting.
    index: usize,
    /// See [`MatrixPress::typed_ts`].
    typed_ms: f64,
}

#[derive(Debug, Clone)]
struct PendingChar {
    ts: f64,
    key: JsString,
    annotation: Option<Annotation>,
}

#[derive(Debug, Clone, Copy)]
struct ParkedRelease {
    row: u32,
    col: u32,
    keycode: u16,
    duration_ms: f64,
}

#[derive(Debug, Clone, Default)]
struct Buffer {
    run_id: String,
    registrations: HashMap<(u32, u32, u64), Annotation>,
    /// The keystroke index of the unreleased press of a key.
    open_presses: HashMap<(u32, u32, u16), usize>,
    parked_releases: VecDeque<ParkedRelease>,
    /// Keystrokes waiting for their char.
    awaiting_char: VecDeque<AwaitingChar>,
    pending_chars: VecDeque<PendingChar>,
    keystrokes: Vec<Buffered>,
    event_count: usize,
    byte_estimate: usize,
    /// A cap was passed; the run is not saved rather than cut short.
    exceeded: bool,
}

/// The estimated JSON size of a keystroke.
fn approx_byte_size(expected: Option<&JsString>, mistake: Option<&JsString>) -> usize {
    110 + expected.map_or(0, crate::js::len) + mistake.map_or(0, crate::js::len)
}

/// Sets the verdict of a keystroke from the char `key`. Backspace takes its
/// keystroke out of the queue but judges nothing.
fn apply_char_verdict(keystroke: &mut Buffered, key: &JsString, correct_override: Option<bool>) {
    if key.as_str() == Some("Backspace") {
        return;
    }
    let stroke = &mut keystroke.stroke;
    if let Some(correct) = correct_override {
        stroke.correct = Some(correct);
    } else if let Some(expected) = &stroke.expected_char {
        stroke.correct = Some(key == expected);
    }
    if stroke.correct == Some(false) {
        stroke.typed_char = Some(key.clone());
        stroke.mistake_key = keystroke.mistake_candidate.clone();
    }
}

impl Buffer {
    fn annotate(&mut self, index: usize, annotation: &Annotation) {
        if let Some(k) = self.keystrokes.get_mut(index) {
            k.word_index = annotation.word_index;
            k.stroke.expected_char = annotation.expected_char.clone();
            k.mistake_candidate = annotation.mistake_key.clone();
        }
    }

    fn matrix_press(&mut self, press: &MatrixPress, kana_input: bool, table: &KeycodeTable) {
        // A press that was not registered has no word to go to.
        let key = (press.row, press.col, press.ts.to_bits());
        let Some(registration) = self.registrations.remove(&key) else { return };
        let size = approx_byte_size(registration.expected_char.as_ref(), registration.mistake_key.as_ref());
        self.event_count += 1;
        self.byte_estimate += size;
        if self.event_count > MAX_RUN_LOG_EVENTS || self.byte_estimate > MAX_RUN_LOG_BYTES {
            self.exceed();
            return;
        }
        let index = self.keystrokes.len();
        self.keystrokes.push(Buffered {
            stroke: RunKeystroke {
                press_ms: press.ts,
                keycode: press.keycode.into(),
                row: press.row.into(),
                col: press.col.into(),
                expected_char: registration.expected_char,
                overlapped: press.overlap,
                ..RunKeystroke::default()
            },
            word_index: registration.word_index,
            mistake_candidate: registration.mistake_key,
        });

        // The release may be here already: it does not wait behind a
        // tap-hold press as the press does.
        let physical = (press.row, press.col, press.keycode);
        let parked = self
            .parked_releases
            .iter()
            .position(|p| (p.row, p.col, p.keycode) == physical)
            .and_then(|at| self.parked_releases.remove(at));
        match parked {
            Some(parked) => {
                if let Some(k) = self.keystrokes.get_mut(index) {
                    k.stroke.release_ms = Some(k.stroke.press_ms + parked.duration_ms);
                }
            }
            None => {
                self.open_presses.insert(physical, index);
            }
        }

        // A hold switches a layer or a modifier and types nothing.
        let may_type = press.action != Some(MatrixAction::Hold)
            && (produces_char(table, press.keycode)
                || (kana_input && is_kana_physical_position_keycode(table, press.keycode)));
        if !may_type {
            return;
        }
        // Since the press itself: the character of a press held back behind a
        // tap-hold key can have been sent long before the press is shipped.
        while self.pending_chars.front().is_some_and(|c| press.ts - c.ts > PAIRING_WINDOW_MS) {
            self.pending_chars.pop_front();
        }
        match self.pending_chars.pop_front() {
            Some(pending) => {
                if let Some(annotation) = &pending.annotation {
                    self.annotate(index, annotation);
                }
                let verdict = pending.annotation.and_then(|a| a.correct_override);
                if let Some(k) = self.keystrokes.get_mut(index) {
                    apply_char_verdict(k, &pending.key, verdict);
                }
            }
            None => {
                self.awaiting_char.push_back(AwaitingChar { index, typed_ms: press.typed_ts });
                if self.awaiting_char.len() > MAX_PENDING_CHAR_CONFIRMATIONS {
                    self.awaiting_char.pop_front();
                }
            }
        }
    }

    fn matrix_release(&mut self, row: u32, col: u32, keycode: u16, duration_ms: f64) {
        if let Some(index) = self.open_presses.remove(&(row, col, keycode)) {
            if let Some(k) = self.keystrokes.get_mut(index) {
                k.stroke.release_ms = Some(k.stroke.press_ms + duration_ms);
            }
            return;
        }
        self.parked_releases.push_back(ParkedRelease { row, col, keycode, duration_ms });
        if self.parked_releases.len() > MAX_PARKED_RELEASES {
            self.parked_releases.pop_front();
        }
    }

    /// Lets the run go unsaved and frees what was kept of it.
    fn exceed(&mut self) {
        *self = Buffer { run_id: std::mem::take(&mut self.run_id), exceeded: true, ..Buffer::default() };
    }

    /// Whether the key of a waiting keystroke can still send a char at `ts`.
    fn may_still_type(&self, waiting: AwaitingChar, ts: f64) -> bool {
        if ts - waiting.typed_ms <= PAIRING_WINDOW_MS {
            return true;
        }
        self.keystrokes.get(waiting.index).is_some_and(|k| {
            ts - k.stroke.press_ms <= MAX_HELD_PAIRING_MS
                && k.stroke.release_ms.is_none_or(|release| ts - release <= RELEASE_SLACK_MS)
        })
    }

    fn char_event(&mut self, key: &JsString, ts: f64, annotation: Option<Annotation>) {
        while self.awaiting_char.front().is_some_and(|&w| !self.may_still_type(w, ts)) {
            self.awaiting_char.pop_front();
        }
        let Some(AwaitingChar { index, .. }) = self.awaiting_char.pop_front() else {
            self.pending_chars.push_back(PendingChar { ts, key: key.clone(), annotation });
            if self.pending_chars.len() > MAX_PENDING_CHAR_CONFIRMATIONS {
                self.pending_chars.pop_front();
            }
            return;
        };
        if let Some(annotation) = &annotation {
            self.annotate(index, annotation);
        }
        if let Some(k) = self.keystrokes.get_mut(index) {
            apply_char_verdict(k, key, annotation.and_then(|a| a.correct_override));
        }
    }
}

/// The average time a key was held is pooled from the presses with a
/// release after the press.
pub fn qualifying_hold_ms(press_ms: f64, release_ms: Option<f64>) -> Option<f64> {
    release_ms.map(|release| release - press_ms).filter(|&held| held > 0.0)
}

#[derive(Debug, Clone, Default)]
pub struct RunLogRecorder {
    buffer: Option<Buffer>,
    /// A paused run, which is not buffered again although it keeps its id.
    poisoned_run_id: Option<String>,
    /// The attribution of the next `char`, taken before the run advanced.
    char_annotation: Option<Annotation>,
}

impl RunLogRecorder {
    pub fn new() -> Self {
        Self::default()
    }

    /// The run a call may record for.
    fn open_run<'a>(&self, context: &'a RecordContext) -> Option<&'a str> {
        let labelled = context.typing_test_label.as_deref().is_some_and(|l| !l.is_empty());
        if !labelled || !context.consent_accepted || !context.window_focused {
            return None;
        }
        context.run_id.as_deref().filter(|id| !id.is_empty() && self.poisoned_run_id.as_deref() != Some(id))
    }

    /// Records a matrix press's word at the time of the press. The two
    /// closures are only called when the gate is open.
    #[expect(clippy::too_many_arguments)]
    pub fn note_registration(
        &mut self,
        context: &RecordContext,
        row: u32,
        col: u32,
        ts: f64,
        word_index: usize,
        expected_char: impl FnOnce() -> Option<JsString>,
        mistake_key: impl FnOnce() -> Option<JsString>,
    ) {
        let Some(run_id) = self.open_run(context) else { return };
        if self.buffer.as_ref().is_none_or(|b| b.run_id != run_id) {
            self.buffer = Some(Buffer { run_id: run_id.to_owned(), ..Buffer::default() });
            self.char_annotation = None;
        }
        if let Some(buffer) = &mut self.buffer
            && !buffer.exceeded
        {
            // Presses that are never emitted stay registered.
            if buffer.registrations.len() >= MAX_RUN_LOG_EVENTS {
                buffer.exceed();
                return;
            }
            let annotation = Annotation {
                word_index,
                expected_char: expected_char(),
                mistake_key: mistake_key(),
                correct_override: None,
            };
            buffer.registrations.insert((row, col, ts.to_bits()), annotation);
        }
    }

    /// Records the word of a `char` before the run takes the key in; the
    /// next [`Self::record`] of a char uses it.
    pub fn note_char_context(
        &mut self,
        context: &RecordContext,
        word_index: usize,
        expected_char: Option<JsString>,
        mistake_key: Option<JsString>,
        correct_override: Option<bool>,
    ) {
        if self.open_run(context).is_none() {
            return;
        }
        self.char_annotation = Some(Annotation { word_index, expected_char, mistake_key, correct_override });
    }

    /// Takes in an analytics event that belongs to a run log.
    pub fn record(&mut self, context: &RecordContext, event: &AnalyticsEvent, table: &KeycodeTable) {
        let Some(run_id) = self.open_run(context) else { return };
        if self.buffer.as_ref().is_none_or(|b| b.run_id != run_id) {
            if !matches!(event, AnalyticsEvent::Char { .. }) {
                return;
            }
            self.buffer = Some(Buffer { run_id: run_id.to_owned(), ..Buffer::default() });
        }
        let Some(buffer) = &mut self.buffer else { return };
        if buffer.exceeded {
            return;
        }
        match event {
            AnalyticsEvent::Matrix(press) => buffer.matrix_press(press, context.kana_input, table),
            AnalyticsEvent::MatrixRelease { row, col, keycode, duration_ms, .. } => {
                buffer.matrix_release(*row, *col, *keycode, *duration_ms);
            }
            AnalyticsEvent::Char { key, ts, repeat } => {
                let annotation = self.char_annotation.take();
                if !repeat {
                    buffer.char_event(key, *ts, annotation);
                }
            }
        }
    }

    /// Drops the buffer (consent revoked, keyboard switched, teardown).
    pub fn discard(&mut self) {
        self.buffer = None;
        self.char_annotation = None;
    }

    /// Drops the buffer of a paused run and keeps it from starting again:
    /// the pause breaks its timeline.
    pub fn discard_run(&mut self, run_id: &str) {
        self.discard();
        self.poisoned_run_id = Some(run_id.to_owned());
    }

    /// The sum and count of the key hold times of `run_id` from
    /// `started_at_ms` on, as [`Self::finish`] would keep them.
    pub fn current_run_hold_stats(&self, run_id: &str, started_at_ms: f64) -> (f64, f64) {
        let Some(buffer) = self.buffer.as_ref().filter(|b| b.run_id == run_id && !b.exceeded) else {
            return (0.0, 0.0);
        };
        buffer
            .keystrokes
            .iter()
            .filter(|k| k.stroke.press_ms - started_at_ms >= 0.0)
            .filter_map(|k| qualifying_hold_ms(k.stroke.press_ms, k.stroke.release_ms))
            .fold((0.0, 0.0), |(sum, count), held| (sum + held, count + 1.0))
    }

    /// The log of the run, taking the buffer: `None` with nothing to save,
    /// for another run's buffer, or past a cap.
    pub fn finish(&mut self, word_results: &[WordResult], meta: &FinishMeta) -> Option<RunKeystrokeLog> {
        let buffer = self.buffer.take()?;
        if buffer.run_id != meta.run_id
            || buffer.exceeded
            || (word_results.is_empty() && meta.in_flight_word.is_none())
        {
            return None;
        }
        let mut by_word: HashMap<usize, Vec<RunKeystroke>> = HashMap::new();
        for k in buffer.keystrokes {
            // A press before the run's start has no place on its timeline.
            if k.stroke.press_ms - meta.started_at_ms < 0.0 {
                continue;
            }
            let mut stroke = k.stroke;
            stroke.press_ms -= meta.started_at_ms;
            stroke.release_ms = stroke.release_ms.map(|r| crate::js::max(0.0, r - meta.started_at_ms));
            by_word.entry(k.word_index).or_default().push(stroke);
        }
        let mut words: Vec<RunWord> = word_results
            .iter()
            .enumerate()
            .map(|(index, result)| RunWord {
                index,
                display: result.word.clone(),
                typed: result.typed.clone(),
                correct: result.correct,
                partial: false,
                keystrokes: by_word.remove(&index).unwrap_or_default(),
            })
            .collect();
        if let Some((display, typed)) = &meta.in_flight_word {
            let index = word_results.len();
            words.push(RunWord {
                index,
                display: display.clone(),
                typed: typed.clone(),
                correct: false,
                partial: true,
                keystrokes: by_word.remove(&index).unwrap_or_default(),
            });
        }
        Some(RunKeystrokeLog {
            run_id: buffer.run_id,
            uid: meta.uid.clone(),
            started_at: pipette_time::iso_8601_millis((meta.started_at_ms + meta.wall_offset_ms) as i64),
            duration_ms: meta.duration_ms,
            mode: meta.mode.clone(),
            language: meta.language.clone(),
            char_correlation_unavailable: meta.char_correlation_unavailable.then_some(true),
            romaji_input: meta.romaji_input.then_some(true),
            line_breaks: meta.line_breaks.clone(),
            words,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(run_id: &str) -> RecordContext {
        RecordContext {
            typing_test_label: Some("words".to_owned()),
            run_id: Some(run_id.to_owned()),
            consent_accepted: true,
            window_focused: true,
            kana_input: false,
        }
    }

    fn press(row: u32, ts: f64) -> AnalyticsEvent {
        AnalyticsEvent::Matrix(MatrixPress {
            row,
            col: 0,
            layer: 0,
            // KC_A
            keycode: 4,
            ts,
            action: None,
            overlap: None,
            poll_gap_ms: None,
            typed_ts: ts,
        })
    }

    fn type_a(ts: f64) -> AnalyticsEvent {
        AnalyticsEvent::Char { key: "a".into(), ts, repeat: false }
    }

    fn register(recorder: &mut RunLogRecorder, run_id: &str, row: u32, ts: f64) {
        recorder.note_registration(&context(run_id), row, 0, ts, 0, || Some("a".into()), || None);
    }

    fn keystrokes(recorder: &mut RunLogRecorder, run_id: &str) -> Vec<RunKeystroke> {
        let word = WordResult { word: "a".into(), typed: "a".into(), correct: true };
        let meta = FinishMeta { run_id: run_id.to_owned(), ..FinishMeta::default() };
        let log = recorder.finish(&[word], &meta).expect("a log");
        log.words.into_iter().flat_map(|w| w.keystrokes).collect()
    }

    #[test]
    fn a_new_run_takes_no_annotation_of_the_one_before() {
        let table = KeycodeTable::new(6);
        let mut recorder = RunLogRecorder::new();
        register(&mut recorder, "old", 1, 1.0);
        recorder.note_char_context(&context("old"), 0, Some("z".into()), None, None);
        register(&mut recorder, "new", 2, 2.0);
        recorder.record(&context("new"), &press(2, 2.0), &table);
        recorder.record(&context("new"), &type_a(2.0), &table);
        assert_eq!(keystrokes(&mut recorder, "new")[0].expected_char, Some("a".into()));
    }

    #[test]
    fn only_the_latest_releases_wait_for_their_press() {
        let table = KeycodeTable::new(6);
        let mut recorder = RunLogRecorder::new();
        recorder.record(&context("run"), &type_a(0.0), &table);
        for row in 0..5 {
            let release = AnalyticsEvent::MatrixRelease {
                row,
                col: 0,
                layer: 0,
                keycode: 4,
                ts: 60.0,
                duration_ms: 50.0,
            };
            recorder.record(&context("run"), &release, &table);
        }
        for row in 0..5 {
            register(&mut recorder, "run", row, 10.0);
            recorder.record(&context("run"), &press(row, 10.0), &table);
        }
        let released: Vec<bool> =
            keystrokes(&mut recorder, "run").iter().map(|k| k.release_ms.is_some()).collect();
        assert_eq!(released, [false, true, true, true, true]);
    }

    #[test]
    fn a_run_past_the_size_limit_is_not_saved_and_holds_nothing() {
        let table = KeycodeTable::new(6);
        let mut recorder = RunLogRecorder::new();
        recorder.record(&context("run"), &type_a(0.0), &table);
        // The byte estimate is passed before the event count.
        let presses = 9_500;
        assert!(presses < MAX_RUN_LOG_EVENTS);
        for i in 0..presses {
            register(&mut recorder, "run", 0, i as f64);
            recorder.record(&context("run"), &press(0, i as f64), &table);
        }
        for i in 0..presses {
            register(&mut recorder, "run", 0, i as f64);
        }
        let buffer = recorder.buffer.as_ref().expect("buffer");
        assert!(buffer.exceeded && buffer.keystrokes.is_empty() && buffer.registrations.is_empty());
        let meta = FinishMeta { run_id: "run".to_owned(), ..FinishMeta::default() };
        assert!(recorder.finish(&[], &meta).is_none());
    }

    #[test]
    fn presses_that_are_never_emitted_do_not_pile_up() {
        let mut recorder = RunLogRecorder::new();
        for i in 0..3 * MAX_RUN_LOG_EVENTS {
            register(&mut recorder, "run", 0, i as f64);
        }
        let buffer = recorder.buffer.as_ref().expect("buffer");
        assert!(buffer.registrations.len() <= MAX_RUN_LOG_EVENTS);
    }
}
