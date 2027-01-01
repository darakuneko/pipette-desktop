// SPDX-License-Identifier: GPL-2.0-or-later
//! The stat cards of a run's timeline, the same in the History dialog and on
//! the completion screen.

use pipette_stats::EMPTY_STAT_VALUE;
use pipette_stats::format::{SummaryItem, fmt_ms, format_duration, format_percent_label};
use pipette_stats::wpm::format_wpm;

use crate::js;
use crate::results::{TypingTestResult, format_kspc};
use crate::run_log::RunKeystrokeLog;
use crate::timeline::word::WordTimelineSummary;

fn number_or_dash(value: Option<f64>) -> String {
    value.map_or_else(|| EMPTY_STAT_VALUE.to_owned(), js::number_to_string)
}

/// Words, or Lines for a run with line structure.
fn words_or_lines_card(result: Option<&TypingTestResult>, log: &RunKeystrokeLog) -> SummaryItem {
    const LINES: &str = "editor.typingTest.lines";
    let word_count = result.map(|r| r.number("wordCount"));
    if let Some(breaks) = &log.line_breaks {
        return SummaryItem::new(LINES, js::number_to_string(breaks.len() as f64 + 1.0));
    }
    if result.is_some_and(|r| r.mode() == Some("tatoeba")) {
        return SummaryItem::new(LINES, number_or_dash(word_count));
    }
    SummaryItem::new("editor.typingTest.words", number_or_dash(word_count))
}

/// The cards in order. Without a saved result the figures only a result has
/// show as a dash; the others come from the log.
pub fn timeline_stat_items(
    result: Option<&TypingTestResult>,
    summary: &WordTimelineSummary,
    log: &RunKeystrokeLog,
) -> Vec<SummaryItem> {
    let dash = || EMPTY_STAT_VALUE.to_owned();
    let duration =
        result.map_or_else(|| js::round(log.duration_ms / 1000.0), TypingTestResult::duration_seconds);
    // The result's WPM is over the whole run; the model's pace leaves out the
    // time between words, so each has its own label.
    let wpm = match result {
        Some(r) => SummaryItem::new("editor.typingTest.history.timeline.stats.runWpm", format_wpm(r.wpm())),
        None => SummaryItem::new(
            "editor.typingTest.history.timeline.stats.wordPace",
            summary.avg_pace.map_or_else(dash, format_wpm),
        ),
    };
    let accuracy = match result {
        Some(r) => Some(r.accuracy() / 100.0),
        None => summary.avg_accuracy.map(|a| a / 100.0),
    };
    let count = |key| number_or_dash(result.and_then(|r| r.get(key)).and_then(js::as_number));
    let hold = result.and_then(TypingTestResult::avg_hold_ms).or(summary.avg_hold_ms);
    vec![
        wpm,
        SummaryItem::new("editor.typingTest.kpm", number_or_dash(result.map(TypingTestResult::kpm))),
        SummaryItem::new("editor.typingTest.history.timeline.stats.accuracy", format_percent_label(accuracy)),
        SummaryItem::new(
            "editor.typingTest.kspc",
            result.and_then(TypingTestResult::kspc).map_or_else(dash, format_kspc),
        ),
        SummaryItem::new("editor.typingTest.history.errorMixLabelSubstitution", count("errorSubstitutions")),
        SummaryItem::new("editor.typingTest.history.errorMixLabelOmission", count("errorOmissions")),
        SummaryItem::new("editor.typingTest.history.errorMixLabelInsertion", count("errorInsertions")),
        SummaryItem::new(
            "editor.typingTest.history.timeline.stats.overlap",
            format_percent_label(summary.avg_overlap),
        ),
        SummaryItem::new("editor.typingTest.history.timeline.stats.avgHold", fmt_ms(hold))
            .description("editor.typingTest.history.timeline.stats.avgHoldTooltip"),
        SummaryItem::new("editor.typingTest.time", format_duration(duration)),
        words_or_lines_card(result, log),
    ]
}
