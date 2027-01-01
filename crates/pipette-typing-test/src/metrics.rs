// SPDX-License-Identifier: GPL-2.0-or-later
//! The live figures of a run, and what the once-a-second tick does.

use crate::config::TypingTestConfig;
use crate::js;
use crate::results::compute_kspc;
use crate::run_state::{RunStatus, TypingTestState};

const MAX_WPM_HISTORY: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypingTestMetrics {
    pub wpm: f64,
    /// Correct characters per minute, shown for imported texts.
    pub kpm: f64,
    pub accuracy: f64,
    /// `None` with nothing confirmed, or after an input method took keys.
    pub kspc: Option<f64>,
    pub elapsed_seconds: f64,
    /// `None` for a run without a time limit.
    pub remaining_seconds: Option<f64>,
}

/// Where a time-bounded run that started at `start` ends.
fn time_limit_end(config: &TypingTestConfig, start: f64) -> Option<f64> {
    config.run_duration_seconds().map(|duration| start + duration * 1000.0)
}

/// Whether a running time-bounded run has no time left.
pub(crate) fn is_time_up(state: &TypingTestState, config: &TypingTestConfig, now_ms: f64) -> bool {
    state.status == RunStatus::Running
        && state
            .start_time
            .zip(config.run_duration_seconds())
            .is_some_and(|(start, duration)| ((now_ms - start) / 1000.0).floor() >= duration)
}

/// The figures of a run. `now_ms` is monotonic.
pub fn metrics(state: &TypingTestState, config: &TypingTestConfig, now_ms: f64) -> TypingTestMetrics {
    let start = state.start_time;
    let now_ms = match start.and_then(|s| time_limit_end(config, s)) {
        Some(limit) => js::min(now_ms, limit),
        None => now_ms,
    };
    let end = state.end_time.unwrap_or(now_ms);
    let per_minute = |count: f64| {
        let minutes = start.map(|s| (end - s) / 60000.0)?;
        (minutes > 0.0).then(|| js::round(count / minutes))
    };
    let total = state.correct_chars + state.incorrect_chars;
    TypingTestMetrics {
        wpm: per_minute(state.correct_chars / 5.0).unwrap_or(0.0),
        kpm: per_minute(state.correct_chars).unwrap_or(0.0),
        accuracy: if total == 0.0 { 100.0 } else { js::round((state.correct_chars / total) * 100.0) },
        kspc: (!state.kspc_uncomputable)
            .then(|| compute_kspc(state.total_keystrokes, state.confirmed_chars))
            .flatten(),
        elapsed_seconds: start.map_or(0.0, |s| js::max(0.0, ((end - s) / 1000.0).floor())),
        remaining_seconds: config.run_duration_seconds().map(|duration| match start {
            None => duration,
            Some(_) if state.end_time.is_some() => 0.0,
            Some(s) => js::max(0.0, duration - ((now_ms - s) / 1000.0).floor()),
        }),
    }
}

/// The tick of every second a run is running: samples the WPM and finishes
/// a time-bounded run whose time is up.
pub fn tick(state: &mut TypingTestState, config: &TypingTestConfig, now_ms: f64) {
    if state.status != RunStatus::Running {
        return;
    }
    let Some(start) = state.start_time else { return };
    // A late tick (after sleep) samples the run as it ended.
    let end = time_limit_end(config, start).map_or(now_ms, |limit| js::min(now_ms, limit));
    let minutes = (end - start) / 60000.0;
    if minutes > 0.0 && state.wpm_history.len() < MAX_WPM_HISTORY {
        state.wpm_history.push(js::round((state.correct_chars / 5.0) / minutes));
    }
    finish_if_time_up(state, config, now_ms);
}

/// Finishes a running time-bounded run whose time is up. It ends when the
/// time ran out, however late this is called.
fn finish_if_time_up(state: &mut TypingTestState, config: &TypingTestConfig, now_ms: f64) {
    if !is_time_up(state, config, now_ms) {
        return;
    }
    let Some(end) = state.start_time.and_then(|start| time_limit_end(config, start)) else { return };
    state.status = RunStatus::Finished;
    state.end_time = Some(end);
}
