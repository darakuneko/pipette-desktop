// SPDX-License-Identifier: GPL-2.0-or-later
//! Saving a finished run and naming its result.

use pipette_js_json::JsString;

use crate::config::{Mode, TypingTestConfig};
use crate::host::sink::{AnalyticsSink, PreparedContext};
use crate::js;
use crate::kana_input::is_kana_input_active;
use crate::results::{ResultInput, TypingTestResult, build_typing_test_result, is_pb_for_config};
use crate::romaji::input::is_romaji_input_active;
use crate::run_log::RunKeystrokeLog;
use crate::run_log::recorder::FinishMeta;
use crate::run_state::{Now, RunStatus, TypingTestState};
use crate::typing_test::TypingTest;
use crate::view_model::LineSnapshot;
use crate::weak_spot::settings::resolve_weak_spot_settings;

/// The line structure of a run for its log. Imported texts and sentence runs
/// have real lines (an empty list is one line); the others take the measured
/// lines of the view, when they are of this run. A break cannot be at or
/// past the last saved word.
pub(crate) fn derive_line_breaks_for_log(
    config: &TypingTestConfig,
    state: &TypingTestState,
    persisted_word_count: usize,
    snapshot: Option<&LineSnapshot>,
) -> Option<Vec<usize>> {
    let before_last = |&i: &usize| i + 1 < persisted_word_count;
    if matches!(config.mode, Mode::FileImport { .. } | Mode::Tatoeba { .. }) {
        return Some(state.line_breaks.iter().copied().filter(before_last).collect());
    }
    let snapshot = snapshot.filter(|s| s.run_id == state.run_id && s.word_count == state.words.len())?;
    let lines = snapshot.lines.as_ref()?;
    let ends = lines
        .iter()
        .take(lines.len().saturating_sub(1))
        .filter_map(|row| row.last().copied())
        .filter(before_last)
        .collect();
    Some(ends)
}

/// What saving a finished run needs besides the test.
pub(crate) struct SaveInput<'a> {
    pub view_only: bool,
    /// Keep a result without a name (on by default); else it is only kept
    /// once named.
    pub save_unnamed: bool,
    /// The keyboard's history, newest first.
    pub history: &'a [TypingTestResult],
    pub line_snapshot: Option<&'a LineSnapshot>,
    pub now: Now,
}

/// What to do after a run finished.
#[derive(Debug, Default)]
pub(crate) struct SaveOutcome {
    /// Add this result to the history.
    pub save_result: Option<TypingTestResult>,
    /// Flush the typing analytics of this keyboard, after the queued events
    /// are sent.
    pub flush_uid: Option<String>,
    /// Store this log under the keyboard.
    pub save_log: Option<(String, RunKeystrokeLog)>,
    /// A paused test saved before is obsolete.
    pub clear_memory: bool,
}

/// What naming the finished result does.
#[derive(Debug)]
pub(crate) enum NameAction {
    Nothing,
    /// Add the held result, now named.
    Save(TypingTestResult),
    /// Rename the saved result of this date.
    Rename {
        date: String,
        name: String,
    },
}

/// The result of the finished run.
#[derive(Debug)]
struct Finished {
    result: TypingTestResult,
    /// Held until it is named, when unnamed results are not kept.
    held: bool,
}

/// Saves each finished run of a test once, by its id.
#[derive(Debug, Default)]
pub(crate) struct ResultSaver {
    saved_run: Option<String>,
    finished: Option<Finished>,
    last_log: Option<RunKeystrokeLog>,
}

impl ResultSaver {
    /// The log of the run that just finished, for the completion screen.
    pub fn last_finished_log(&self) -> Option<&RunKeystrokeLog> {
        self.last_log.as_ref()
    }

    /// The finished run's result: as the history has it, else as it was
    /// built.
    pub fn finished_result<'a>(&'a self, history: &'a [TypingTestResult]) -> Option<&'a TypingTestResult> {
        let finished = self.finished.as_ref()?;
        let date = finished.result.date();
        let listed = (!finished.held).then(|| history.iter().find(|r| r.date() == date)).flatten();
        Some(listed.unwrap_or(&finished.result))
    }

    /// Whether the finished result is saved only once it has a name.
    pub fn holds_result(&self) -> bool {
        self.finished.as_ref().is_some_and(|finished| finished.held)
    }

    /// Names the finished result. A blank name leaves a held result
    /// unsaved, and clears the name of a saved one.
    pub fn name_finished_result(&mut self, name: &str) -> NameAction {
        let Some(finished) = &mut self.finished else { return NameAction::Nothing };
        if finished.held {
            let trimmed = name.trim_matches(is_js_space);
            if trimmed.is_empty() {
                return NameAction::Nothing;
            }
            finished.result.set("name", trimmed);
            finished.held = false;
            return NameAction::Save(finished.result.clone());
        }
        finished.result.set("name", name);
        NameAction::Rename { date: finished.result.date().to_owned(), name: name.to_owned() }
    }

    /// Call after every change of the test.
    pub fn on_state(
        &mut self,
        test: &mut TypingTest<PreparedContext>,
        sink: &mut AnalyticsSink,
        input: &SaveInput<'_>,
    ) -> SaveOutcome {
        let mut outcome = SaveOutcome::default();
        if test.state().status != RunStatus::Finished {
            self.finished = None;
            self.last_log = None;
            return outcome;
        }
        if input.view_only || self.saved_run.as_ref() == Some(&test.state().run_id) {
            return outcome;
        }
        self.saved_run = Some(test.state().run_id.clone());
        let uid = sink.keyboard_uid().filter(|uid| !uid.is_empty()).map(str::to_owned);
        // Queued presses reach the recorder before its hold times are read.
        if uid.is_some() {
            test.reset_matrix_press_tracking(sink);
        }

        let Now { monotonic_ms, wall_ms } = input.now;
        let metrics = test.metrics(monotonic_ms);
        let (state, config, language) = (test.state(), test.config(), test.language());
        let elapsed = match (state.start_time, state.end_time) {
            (Some(start), Some(end)) => js::max(0.0, end - start),
            _ => 0.0,
        };
        let started_at_ms = state.start_time.unwrap_or(monotonic_ms);
        let capable = Some(state.romaji_capable);
        let romaji_active = is_romaji_input_active(config, language, capable);
        // The toggle can be on for a run that sampled normally, so the run's
        // own profile says whether it was biased.
        let weak = state.weak_spot_profile.is_some();
        let weak_settings = (weak && config.has_weak_spot_fields())
            .then(|| resolve_weak_spot_settings(config.weak_spot.as_ref()).to_value());
        let file_name = matches!(config.mode, Mode::FileImport { .. })
            .then(|| state.current_quote.as_ref().map(|q| &q.source))
            .flatten();
        let mut result = build_typing_test_result(ResultInput {
            date: pipette_time::iso_8601_millis(wall_ms as i64),
            run_id: Some(&state.run_id),
            correct_chars: state.correct_chars,
            incorrect_chars: state.incorrect_chars,
            word_count: state.current_word_index as f64,
            wpm: metrics.wpm,
            accuracy: metrics.accuracy,
            elapsed_ms: elapsed,
            config,
            language,
            wpm_history: &state.wpm_history,
            file_import_text_name: file_name,
            romaji_active,
            kana_active: is_kana_input_active(config, language, capable),
            mistakes: &state.mistakes,
            total_keystrokes: state.total_keystrokes,
            confirmed_chars: state.confirmed_chars,
            kspc_uncomputable: state.kspc_uncomputable,
            word_results: &state.word_results,
            hold_stats: Some(sink.recorder().current_run_hold_stats(&state.run_id, started_at_ms)),
            weak_spot_training_mode: weak,
            weak_spot_settings: weak_settings,
        });
        let pb = is_pb_for_config(&result, input.history);
        result.set("isPb", pb);
        let held = !input.save_unnamed;
        outcome.save_result = (!held).then(|| result.clone());
        self.finished = Some(Finished { result, held });
        outcome.flush_uid = uid.clone();

        // What was typed of a word the run ended in.
        let typed: &JsString =
            if state.current_input.is_empty() { &state.romaji_keystrokes } else { &state.current_input };
        let in_flight_word = state
            .current_word()
            .filter(|_| !typed.is_empty())
            .map(|display| (display.clone(), typed.clone()));
        let persisted = state.word_results.len() + usize::from(in_flight_word.is_some());
        let meta = FinishMeta {
            uid: String::new(),
            run_id: state.run_id.clone(),
            started_at_ms,
            wall_offset_ms: input.now.wall_offset_ms(),
            duration_ms: elapsed,
            mode: config.mode.as_str().to_owned(),
            language: language.to_owned(),
            char_correlation_unavailable: state.kspc_uncomputable,
            romaji_input: romaji_active,
            in_flight_word,
            line_breaks: derive_line_breaks_for_log(config, state, persisted, input.line_snapshot),
        };
        self.last_log = sink.finish_run_log(&state.word_results, meta);
        outcome.save_log = uid.zip(self.last_log.clone());
        outcome.clear_memory = true;
        outcome
    }
}

/// The characters `trim()` removes.
fn is_js_space(c: char) -> bool {
    u16::try_from(u32::from(c)).is_ok_and(pipette_entry_store::is_js_whitespace)
}
