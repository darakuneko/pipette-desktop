// SPDX-License-Identifier: GPL-2.0-or-later
//! The per-line timeline: the words of a line share one axis.

use pipette_js_json::JsString;
use pipette_keycodes::KeycodeTable;

use crate::run_log::{RunKeystroke, RunKeystrokeLog, RunWord};
use crate::timeline::word::{
    GAP_DISPLAY_CAP_MS, WordTimelineSegment, build_keystroke_stream, computed_scored_word_char_counts,
    lead_in, push_stream,
};

/// A longer gap is a pause in the line view, between words too.
pub const LINE_BLANK_THRESHOLD_MS: f64 = 250.0;

/// Where a word starts on its line's axis.
#[derive(Debug, Clone, PartialEq)]
pub struct LineWordBoundary {
    pub index: usize,
    pub display: JsString,
    pub typed: JsString,
    pub partial: bool,
    pub start_ms: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LineTimelineStats {
    /// Keystrokes per minute of the line's span.
    pub kpm: Option<f64>,
    /// 0 to 100.
    pub accuracy: Option<f64>,
    pub overlap_rate: Option<f64>,
    pub duration_seconds: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineTimelineLine {
    pub line_index: usize,
    pub words: Vec<LineWordBoundary>,
    pub segments: Vec<WordTimelineSegment>,
    pub lane_count: usize,
    pub stats: LineTimelineStats,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineTimelineModel {
    pub lines: Vec<LineTimelineLine>,
    pub max_display_ms: f64,
    pub char_correlation_unavailable: bool,
}

/// The words of each line; a break is the index of a line's last word.
pub fn group_words_into_lines<'a>(words: &'a [RunWord], line_breaks: &[usize]) -> Vec<&'a [RunWord]> {
    let mut lines = Vec::with_capacity(line_breaks.len() + 1);
    let mut start = 0;
    for &brk in line_breaks {
        let end = (brk + 1).min(words.len());
        lines.push(words.get(start.min(end)..end).unwrap_or_default());
        start = brk + 1;
    }
    lines.push(words.get(start..).unwrap_or_default());
    lines
}

fn boundary(word: &RunWord, start_ms: f64) -> LineWordBoundary {
    LineWordBoundary {
        index: word.index,
        display: word.display.clone(),
        typed: word.typed.clone(),
        partial: word.partial,
        start_ms,
    }
}

struct Built {
    line: LineTimelineLine,
    max_end_ms: f64,
    last_observed_true_ms: Option<f64>,
}

fn build_line(
    words: &[RunWord],
    line_index: usize,
    last_observed: Option<f64>,
    first_global_index: usize,
    total_words: usize,
    romaji_input: bool,
    table: &KeycodeTable,
) -> Built {
    let mut tagged: Vec<(&RunKeystroke, usize)> =
        words.iter().enumerate().flat_map(|(i, w)| w.keystrokes.iter().map(move |k| (k, i))).collect();
    tagged.sort_by(|a, b| crate::js::cmp_numbers(a.0.press_ms, b.0.press_ms));

    let keystrokes: Vec<RunKeystroke> = tagged.iter().map(|&(k, _)| k.clone()).collect();
    let Some(first_press) = keystrokes.first().map(|k| k.press_ms) else {
        let line = LineTimelineLine {
            line_index,
            words: words.iter().map(|w| boundary(w, 0.0)).collect(),
            segments: Vec::new(),
            lane_count: 0,
            stats: LineTimelineStats::default(),
        };
        return Built { line, max_end_ms: 0.0, last_observed_true_ms: None };
    };

    let mut segments = Vec::new();
    let mut cursor = 0.0;
    // Only a pause before the line is a lead-in; one inside it is a blank.
    if let Some(pause) = lead_in(last_observed, first_press, LINE_BLANK_THRESHOLD_MS) {
        segments.push(WordTimelineSegment::LeadInPause(pause));
        cursor += GAP_DISPLAY_CAP_MS;
    }
    let stream = build_keystroke_stream(&keystrokes, LINE_BLANK_THRESHOLD_MS, cursor, table);
    push_stream(&mut segments, &stream);

    // Each word starts at its first bar; one without keystrokes where the
    // word before ended.
    let mut spans: Vec<Option<(f64, f64)>> = vec![None; words.len()];
    for (&(_, word), segment) in tagged.iter().zip(&stream.keystrokes) {
        if let Some(span) = spans.get_mut(word) {
            let (_, end) = span.get_or_insert((segment.start_ms, f64::NEG_INFINITY));
            *end = crate::js::max(*end, segment.end_ms);
        }
    }
    let mut carry = 0.0;
    let boundaries = words
        .iter()
        .zip(&spans)
        .map(|(w, span)| {
            let start = span.map_or(carry, |(start, _)| start);
            carry = span.map_or(carry, |(_, end)| end);
            boundary(w, start)
        })
        .collect();

    let duration_ms = stream.last_observed_true_ms - first_press;
    let kpm = (duration_ms > 0.0).then(|| keystrokes.len() as f64 / (duration_ms / 60_000.0));
    let (mut correct, mut incorrect, mut scored_any) = (0.0, 0.0, false);
    for (i, word) in words.iter().enumerate() {
        let last = first_global_index + i + 1 == total_words;
        let Some(scored) = computed_scored_word_char_counts(word, last, romaji_input) else {
            continue;
        };
        if scored.correct + scored.incorrect > 0.0 {
            scored_any = true;
            correct += scored.correct;
            incorrect += scored.incorrect;
        }
    }
    let stats = LineTimelineStats {
        kpm,
        accuracy: scored_any.then(|| (correct / (correct + incorrect)) * 100.0),
        overlap_rate: stream.samples.overlap_rate(),
        duration_seconds: duration_ms / 1000.0,
    };
    Built {
        line: LineTimelineLine {
            line_index,
            words: boundaries,
            segments,
            lane_count: stream.lane_count,
            stats,
        },
        max_end_ms: stream.max_end_ms,
        last_observed_true_ms: Some(stream.last_observed_true_ms),
    }
}

/// The per-line model, `None` for a log without line structure.
pub fn build_line_timeline(log: &RunKeystrokeLog, table: &KeycodeTable) -> Option<LineTimelineModel> {
    let line_breaks = log.line_breaks.as_ref()?;
    let mut last_observed = None;
    let mut max_display_ms = 0.0;
    let mut global_index = 0;
    let lines = group_words_into_lines(&log.words, line_breaks)
        .into_iter()
        .enumerate()
        .map(|(line_index, words)| {
            let built = build_line(
                words,
                line_index,
                last_observed,
                global_index,
                log.words.len(),
                log.romaji_input == Some(true),
                table,
            );
            global_index += words.len();
            last_observed = built.last_observed_true_ms.or(last_observed);
            max_display_ms = crate::js::max(max_display_ms, built.max_end_ms);
            built.line
        })
        .collect();
    Some(LineTimelineModel {
        lines,
        max_display_ms,
        char_correlation_unavailable: log.char_correlation_unavailable == Some(true),
    })
}
