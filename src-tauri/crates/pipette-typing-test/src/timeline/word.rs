// SPDX-License-Identifier: GPL-2.0-or-later
//! The per-word timeline.

use pipette_js_json::JsString;
use pipette_keycodes::KeycodeTable;

use crate::matrix::char_map::{CharResult, resolve_char_from_keycode};
use crate::run_log::recorder::qualifying_hold_ms;
use crate::run_log::{RunKeystroke, RunKeystrokeLog, RunWord};
use crate::run_state::compute_word_char_counts;

/// The width of a press without an observed release, which says nothing
/// about its length.
pub const MIN_BAR_MS: f64 = 30.0;
/// A longer gap is drawn as a pause in the word view.
pub const WORD_BLANK_THRESHOLD_MS: f64 = 1000.0;
/// The most of the axis any gap takes. The cap applies to every gap, so a
/// longer gap never draws shorter than a shorter one.
pub const GAP_DISPLAY_CAP_MS: f64 = 250.0;

#[derive(Debug, Clone, PartialEq)]
pub struct KeystrokeSegment {
    pub start_ms: f64,
    pub end_ms: f64,
    /// The press time of the run, never compressed.
    pub true_start_ms: f64,
    pub lane: usize,
    pub correct: Option<bool>,
    pub overlapped: Option<bool>,
    /// `end_ms` is [`MIN_BAR_MS`], not a release.
    pub open_ended: bool,
    /// The expected character, else what the keycode types.
    pub label: JsString,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlankSegment {
    pub start_ms: f64,
    pub end_ms: f64,
    /// The gap's real length.
    pub true_duration_ms: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WordTimelineSegment {
    Keystroke(KeystrokeSegment),
    Blank(BlankSegment),
    /// A pause before the row, drawn at its start.
    LeadInPause(BlankSegment),
}

/// What a bar or marker shows, which decides its colour and legend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineFillKind {
    Normal,
    Mistake,
    Overlap,
    Unjudged,
    Blank,
    LeadIn,
}

impl TimelineFillKind {
    /// The legend entries in order.
    pub const ALL: [TimelineFillKind; 6] = [
        TimelineFillKind::Normal,
        TimelineFillKind::Mistake,
        TimelineFillKind::Overlap,
        TimelineFillKind::Unjudged,
        TimelineFillKind::Blank,
        TimelineFillKind::LeadIn,
    ];

    /// The kind of a keystroke bar: an overlap shows before a mistake.
    pub fn of(segment: &KeystrokeSegment) -> Self {
        match (segment.overlapped, segment.correct) {
            (Some(true), _) => TimelineFillKind::Overlap,
            (_, Some(false)) => TimelineFillKind::Mistake,
            (_, None) => TimelineFillKind::Unjudged,
            _ => TimelineFillKind::Normal,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            TimelineFillKind::Normal => "editor.typingTest.history.timeline.legend.normal",
            TimelineFillKind::Mistake => "editor.typingTest.history.timeline.legend.mistake",
            TimelineFillKind::Overlap => "editor.typingTest.history.timeline.legend.overlap",
            TimelineFillKind::Unjudged => "editor.typingTest.history.timeline.legend.unjudged",
            TimelineFillKind::Blank => "editor.typingTest.history.timeline.legend.blank",
            TimelineFillKind::LeadIn => "editor.typingTest.history.timeline.legend.leadIn",
        }
    }

    pub fn tooltip_key(self) -> Option<&'static str> {
        match self {
            TimelineFillKind::Overlap => Some("editor.typingTest.history.timeline.legend.overlapTooltip"),
            TimelineFillKind::Unjudged => Some("editor.typingTest.history.timeline.legend.unjudgedTooltip"),
            TimelineFillKind::Blank => Some("editor.typingTest.history.timeline.legend.blankTooltip"),
            _ => None,
        }
    }
}

/// Overlap and hold counts, each `None` without a sample.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Samples {
    pub overlap_observed: Option<f64>,
    pub overlap_true: Option<f64>,
    pub hold_sum_ms: Option<f64>,
    pub hold_samples: Option<f64>,
}

impl Samples {
    pub fn overlap_rate(&self) -> Option<f64> {
        Some(self.overlap_true? / self.overlap_observed?)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WordTimelineStats {
    /// Words (correct characters / 5) per minute of the word's own span.
    pub word_pace: Option<f64>,
    /// 0 to 100.
    pub accuracy: Option<f64>,
    pub overlap_rate: Option<f64>,
    pub samples: Samples,
    pub correct_chars: Option<f64>,
    pub incorrect_chars: Option<f64>,
    /// From the first press to the last release or press.
    pub duration_ms: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WordTimelineWord {
    pub index: usize,
    pub display: JsString,
    pub typed: JsString,
    pub partial: bool,
    pub segments: Vec<WordTimelineSegment>,
    pub lane_count: usize,
    pub stats: WordTimelineStats,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WordTimelineModel {
    pub words: Vec<WordTimelineWord>,
    pub max_display_ms: f64,
    pub char_correlation_unavailable: bool,
}

/// Figures over the whole run, pooled over events rather than averaged over
/// words.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WordTimelineSummary {
    pub avg_pace: Option<f64>,
    pub avg_accuracy: Option<f64>,
    pub avg_overlap: Option<f64>,
    pub avg_hold_ms: Option<f64>,
}

fn label(keystroke: &RunKeystroke, table: &KeycodeTable) -> JsString {
    if let Some(expected) = keystroke.expected_char.as_ref().filter(|c| !c.is_empty()) {
        return expected.clone();
    }
    let code = u16::try_from(keystroke.keycode as i64).ok();
    match code.and_then(|code| resolve_char_from_keycode(table, code)) {
        Some(CharResult::Char(c)) => c.into(),
        Some(CharResult::Action(action)) => action.as_str().into(),
        None => "".into(),
    }
}

/// Puts each bar into the first lane free at its start.
fn assign_lanes(segments: &mut [KeystrokeSegment]) -> usize {
    let mut lane_ends: Vec<f64> = Vec::new();
    for segment in segments {
        let lane = lane_ends.iter().position(|&end| end <= segment.start_ms);
        segment.lane = lane.unwrap_or(lane_ends.len());
        match lane.and_then(|l| lane_ends.get_mut(l)) {
            Some(end) => *end = segment.end_ms,
            None => lane_ends.push(segment.end_ms),
        }
    }
    lane_ends.len()
}

/// The bars and pauses of keystrokes in press order.
#[derive(Debug, Clone)]
pub struct KeystrokeStream {
    pub keystrokes: Vec<KeystrokeSegment>,
    pub blanks: Vec<BlankSegment>,
    pub lane_count: usize,
    pub max_end_ms: f64,
    /// The latest release or press.
    pub last_observed_true_ms: f64,
    pub samples: Samples,
}

/// `keystrokes` sorted by press, not empty; the axis starts at
/// `start_cursor`.
pub fn build_keystroke_stream(
    keystrokes: &[RunKeystroke],
    blank_threshold_ms: f64,
    start_cursor: f64,
    table: &KeycodeTable,
) -> KeystrokeStream {
    let mut segments = Vec::with_capacity(keystrokes.len());
    let mut blanks = Vec::new();
    let mut cursor = start_cursor;
    let (mut observed, mut overlapped) = (0.0, 0.0);
    let (mut hold_sum, mut hold_count) = (0.0, 0.0);
    let mut previous: Option<&RunKeystroke> = None;
    let mut last_observed = f64::NEG_INFINITY;
    let mut max_end = f64::NEG_INFINITY;

    for k in keystrokes {
        if let Some(prev) = previous {
            let gap = match prev.release_ms {
                Some(release) => {
                    // A gap is only measured from an observed release.
                    let true_gap = k.press_ms - release;
                    let display = crate::js::min(true_gap, GAP_DISPLAY_CAP_MS);
                    if true_gap >= blank_threshold_ms {
                        blanks.push(BlankSegment {
                            start_ms: cursor,
                            end_ms: cursor + display,
                            true_duration_ms: true_gap,
                        });
                    }
                    display
                }
                // The open sliver already took its width of the axis.
                None => crate::js::max(0.0, k.press_ms - prev.press_ms - MIN_BAR_MS),
            };
            cursor += gap;
        }
        previous = Some(k);

        let start_ms = cursor;
        let length = k.release_ms.unwrap_or(k.press_ms + MIN_BAR_MS) - k.press_ms;
        let end_ms = start_ms + length;
        cursor = end_ms;
        if let Some(overlap) = k.overlapped {
            observed += 1.0;
            if overlap {
                overlapped += 1.0;
            }
        }
        if let Some(held) = qualifying_hold_ms(k.press_ms, k.release_ms) {
            hold_sum += held;
            hold_count += 1.0;
        }
        last_observed = crate::js::max(last_observed, k.release_ms.unwrap_or(k.press_ms));
        max_end = crate::js::max(max_end, end_ms);
        segments.push(KeystrokeSegment {
            start_ms,
            end_ms,
            true_start_ms: k.press_ms,
            lane: 0,
            correct: k.correct,
            overlapped: k.overlapped,
            open_ended: k.release_ms.is_none(),
            label: label(k, table),
        });
    }

    let lane_count = assign_lanes(&mut segments);
    KeystrokeStream {
        keystrokes: segments,
        blanks,
        lane_count,
        max_end_ms: max_end,
        last_observed_true_ms: last_observed,
        samples: Samples {
            overlap_observed: (observed > 0.0).then_some(observed),
            overlap_true: (observed > 0.0).then_some(overlapped),
            hold_sum_ms: (hold_count > 0.0).then_some(hold_sum),
            hold_samples: (hold_count > 0.0).then_some(hold_count),
        },
    }
}

/// The segments of a stream, pauses first so bars draw over them.
pub(crate) fn push_stream(segments: &mut Vec<WordTimelineSegment>, stream: &KeystrokeStream) {
    segments.extend(stream.blanks.iter().copied().map(WordTimelineSegment::Blank));
    segments.extend(stream.keystrokes.iter().cloned().map(WordTimelineSegment::Keystroke));
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoredCharCounts {
    pub correct: f64,
    pub incorrect: f64,
}

/// The counts behind a word's accuracy; `None` for a word not submitted or
/// without keystrokes, and in a romaji run (where the keys and the word are
/// different text). The run's last word has no separator.
pub fn computed_scored_word_char_counts(
    word: &RunWord,
    is_run_last_word: bool,
    romaji_input: bool,
) -> Option<ScoredCharCounts> {
    if word.partial || word.keystrokes.is_empty() || romaji_input {
        return None;
    }
    let counts = compute_word_char_counts(&word.display, &word.typed);
    let correct = if is_run_last_word { counts.correct - 1.0 } else { counts.correct };
    Some(ScoredCharCounts { correct, incorrect: counts.incorrect })
}

/// The keystrokes of a word by press time.
pub(crate) fn sorted_by_press(word: &RunWord) -> Vec<RunKeystroke> {
    let mut keystrokes = word.keystrokes.clone();
    keystrokes.sort_by(|a, b| crate::js::cmp_numbers(a.press_ms, b.press_ms));
    keystrokes
}

/// A pause before a row, when the gap since the last row is long enough.
pub(crate) fn lead_in(last: Option<f64>, first_press: f64, threshold: f64) -> Option<BlankSegment> {
    let gap = first_press - last?;
    (gap >= threshold).then_some(BlankSegment {
        start_ms: 0.0,
        end_ms: GAP_DISPLAY_CAP_MS,
        true_duration_ms: gap,
    })
}

fn stats(
    word: &RunWord,
    duration_ms: f64,
    samples: Samples,
    is_run_last_word: bool,
    romaji_input: bool,
) -> WordTimelineStats {
    let mut out = WordTimelineStats {
        overlap_rate: samples.overlap_rate(),
        samples,
        duration_ms,
        ..WordTimelineStats::default()
    };
    let Some(scored) = computed_scored_word_char_counts(word, is_run_last_word, romaji_input) else {
        return out;
    };
    let total = scored.correct + scored.incorrect;
    if total > 0.0 {
        out.accuracy = Some((scored.correct / total) * 100.0);
        out.correct_chars = Some(scored.correct);
        out.incorrect_chars = Some(scored.incorrect);
    }
    let minutes = duration_ms / 60_000.0;
    out.word_pace = (minutes > 0.0).then(|| (scored.correct / 5.0) / minutes);
    out
}

pub fn build_word_timeline(log: &RunKeystrokeLog, table: &KeycodeTable) -> WordTimelineModel {
    let mut last_observed: Option<f64> = None;
    let mut max_display_ms = 0.0;
    let count = log.words.len();
    let words = log
        .words
        .iter()
        .enumerate()
        .map(|(i, word)| {
            let keystrokes = sorted_by_press(word);
            let mut segments = Vec::new();
            let mut lane_count = 0;
            let mut duration = 0.0;
            let mut samples = Samples::default();
            if let Some(first) = keystrokes.first() {
                let mut cursor = 0.0;
                if let Some(pause) = lead_in(last_observed, first.press_ms, WORD_BLANK_THRESHOLD_MS) {
                    segments.push(WordTimelineSegment::LeadInPause(pause));
                    cursor += GAP_DISPLAY_CAP_MS;
                }
                let stream = build_keystroke_stream(&keystrokes, WORD_BLANK_THRESHOLD_MS, cursor, table);
                push_stream(&mut segments, &stream);
                duration = stream.last_observed_true_ms - first.press_ms;
                lane_count = stream.lane_count;
                samples = stream.samples;
                last_observed = Some(stream.last_observed_true_ms);
                max_display_ms = crate::js::max(max_display_ms, stream.max_end_ms);
            }
            WordTimelineWord {
                index: word.index,
                display: word.display.clone(),
                typed: word.typed.clone(),
                partial: word.partial,
                segments,
                lane_count,
                stats: stats(word, duration, samples, i + 1 == count, log.romaji_input == Some(true)),
            }
        })
        .collect();
    WordTimelineModel {
        words,
        max_display_ms,
        char_correlation_unavailable: log.char_correlation_unavailable == Some(true),
    }
}

pub fn build_word_timeline_summary(model: &WordTimelineModel) -> WordTimelineSummary {
    let sum = |values: &mut dyn Iterator<Item = f64>| values.fold(0.0, |a, b| a + b);
    let scored = || model.words.iter().filter(|w| w.stats.accuracy.is_some());
    let correct = sum(&mut scored().filter_map(|w| w.stats.correct_chars));
    let incorrect = sum(&mut scored().filter_map(|w| w.stats.incorrect_chars));
    let total = correct + incorrect;
    // A scored word without a span would add characters but no time.
    let paced = || scored().filter(|w| w.stats.word_pace.is_some());
    let paced_correct = sum(&mut paced().filter_map(|w| w.stats.correct_chars));
    let span_minutes = sum(&mut paced().map(|w| w.stats.duration_ms / 60_000.0));
    let samples = || model.words.iter().map(|w| w.stats.samples);
    let observed = sum(&mut samples().filter_map(|s| s.overlap_observed));
    let overlapped = sum(&mut samples().filter_map(|s| s.overlap_true));
    let held = sum(&mut samples().filter_map(|s| s.hold_sum_ms));
    let holds = sum(&mut samples().filter_map(|s| s.hold_samples));
    WordTimelineSummary {
        avg_pace: (span_minutes > 0.0).then(|| (paced_correct / 5.0) / span_minutes),
        avg_accuracy: (total > 0.0).then(|| (correct / total) * 100.0),
        avg_overlap: (observed > 0.0).then(|| overlapped / observed),
        avg_hold_ms: (holds > 0.0).then(|| held / holds),
    }
}
