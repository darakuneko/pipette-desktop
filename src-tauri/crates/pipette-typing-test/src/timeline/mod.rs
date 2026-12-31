// SPDX-License-Identifier: GPL-2.0-or-later
//! The keystroke timeline of a run log, per word or per line, in "display
//! milliseconds": one axis with pauses capped, which a view only scales.

mod line;
mod stats;
mod word;

pub use line::{
    LINE_BLANK_THRESHOLD_MS, LineTimelineLine, LineTimelineModel, LineTimelineStats, LineWordBoundary,
    build_line_timeline, group_words_into_lines,
};
pub use stats::timeline_stat_items;
pub use word::{
    BlankSegment, GAP_DISPLAY_CAP_MS, KeystrokeSegment, KeystrokeStream, MIN_BAR_MS, ScoredCharCounts,
    TimelineFillKind, WORD_BLANK_THRESHOLD_MS, WordTimelineModel, WordTimelineSegment, WordTimelineStats,
    WordTimelineSummary, WordTimelineWord, build_keystroke_stream, build_word_timeline,
    build_word_timeline_summary, computed_scored_word_char_counts,
};

use pipette_keycodes::KeycodeTable;

use crate::run_log::RunKeystrokeLog;

/// What the timeline view shows for a log.
#[derive(Debug, Clone)]
pub struct TimelineModel {
    /// Per line when the log has line structure, else per word.
    pub line_model: Option<LineTimelineModel>,
    /// Always built: the summary cards use it either way.
    pub word_model: WordTimelineModel,
    pub summary: WordTimelineSummary,
}

impl TimelineModel {
    pub fn new(log: &RunKeystrokeLog, table: &KeycodeTable) -> Self {
        let word_model = build_word_timeline(log, table);
        let summary = build_word_timeline_summary(&word_model);
        let line_model = build_line_timeline(log, table);
        Self { line_model, word_model, summary }
    }

    /// The axis width of the rows shown.
    pub fn active_max_display_ms(&self) -> f64 {
        self.line_model.as_ref().map_or(self.word_model.max_display_ms, |m| m.max_display_ms)
    }

    pub fn char_correlation_unavailable(&self) -> bool {
        self.word_model.char_correlation_unavailable
    }
}
