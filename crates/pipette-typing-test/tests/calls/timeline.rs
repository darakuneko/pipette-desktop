// SPDX-License-Identifier: GPL-2.0-or-later
//! The keystroke timelines and their stat cards.

use pipette_js_json::Value;
use pipette_typing_test::run_log::recorder::qualifying_hold_ms;
use pipette_typing_test::run_log::{RunKeystroke, RunKeystrokeLog, RunWord};
use pipette_typing_test::timeline::*;

use crate::common::*;
use crate::stats::result;
use crate::{Call, list, num, obj, opt, opt_num, size};

fn segment(s: &KeystrokeSegment) -> Value {
    obj([
        ("kind", "keystroke".into()),
        ("startMs", num(s.start_ms)),
        ("endMs", num(s.end_ms)),
        ("trueStartMs", num(s.true_start_ms)),
        ("lane", size(s.lane)),
        ("correct", opt(s.correct)),
        ("overlapped", opt(s.overlapped)),
        ("openEnded", opt(s.open_ended.then_some(true))),
        ("label", Value::String(s.label.clone())),
    ])
}

fn pause(kind: &str, s: &BlankSegment) -> Value {
    obj([
        ("kind", kind.into()),
        ("startMs", num(s.start_ms)),
        ("endMs", num(s.end_ms)),
        ("trueDurationMs", num(s.true_duration_ms)),
    ])
}

fn segments(items: &[WordTimelineSegment]) -> Value {
    list(items, |s| match s {
        WordTimelineSegment::Keystroke(k) => segment(k),
        WordTimelineSegment::Blank(b) => pause("blank", b),
        WordTimelineSegment::LeadInPause(b) => pause("leadInPause", b),
    })
}

fn word_stats(s: &WordTimelineStats) -> Value {
    obj([
        ("wordPace", opt_num(s.word_pace)),
        ("accuracy", opt_num(s.accuracy)),
        ("overlapRate", opt_num(s.overlap_rate)),
        ("overlapObserved", opt_num(s.samples.overlap_observed)),
        ("overlapTrue", opt_num(s.samples.overlap_true)),
        ("holdSumMs", opt_num(s.samples.hold_sum_ms)),
        ("holdSamples", opt_num(s.samples.hold_samples)),
        ("correctChars", opt_num(s.correct_chars)),
        ("incorrectChars", opt_num(s.incorrect_chars)),
        ("durationMs", num(s.duration_ms)),
    ])
}

fn parse_word_stats(s: &Value) -> WordTimelineStats {
    let n = |k| opt_number(get(s, k));
    let mut stats = WordTimelineStats {
        word_pace: n("wordPace"),
        accuracy: n("accuracy"),
        overlap_rate: n("overlapRate"),
        correct_chars: n("correctChars"),
        incorrect_chars: n("incorrectChars"),
        duration_ms: n("durationMs").unwrap_or_default(),
        ..WordTimelineStats::default()
    };
    stats.samples.overlap_observed = n("overlapObserved");
    stats.samples.overlap_true = n("overlapTrue");
    stats.samples.hold_sum_ms = n("holdSumMs");
    stats.samples.hold_samples = n("holdSamples");
    stats
}

fn word_model(m: &WordTimelineModel) -> Value {
    obj([
        (
            "words",
            list(&m.words, |w| {
                obj([
                    ("index", size(w.index)),
                    ("display", Value::String(w.display.clone())),
                    ("typed", Value::String(w.typed.clone())),
                    ("partial", w.partial.into()),
                    ("segments", segments(&w.segments)),
                    ("laneCount", size(w.lane_count)),
                    ("stats", word_stats(&w.stats)),
                ])
            }),
        ),
        ("maxDisplayMs", num(m.max_display_ms)),
        ("charCorrelationUnavailable", m.char_correlation_unavailable.into()),
    ])
}

fn parse_word_model(v: &Value) -> WordTimelineModel {
    WordTimelineModel {
        words: array(get(v, "words"))
            .iter()
            .map(|w| WordTimelineWord {
                index: number(get(w, "index")) as usize,
                display: js(get(w, "display")),
                typed: js(get(w, "typed")),
                partial: boolean(get(w, "partial")),
                segments: Vec::new(),
                lane_count: number(get(w, "laneCount")) as usize,
                stats: parse_word_stats(get(w, "stats")),
            })
            .collect(),
        max_display_ms: number(get(v, "maxDisplayMs")),
        char_correlation_unavailable: boolean(get(v, "charCorrelationUnavailable")),
    }
}

fn line_model(m: &LineTimelineModel) -> Value {
    obj([
        (
            "lines",
            list(&m.lines, |l| {
                let words = list(&l.words, |w| {
                    obj([
                        ("index", size(w.index)),
                        ("display", Value::String(w.display.clone())),
                        ("typed", Value::String(w.typed.clone())),
                        ("partial", w.partial.into()),
                        ("startMs", num(w.start_ms)),
                    ])
                });
                let stats = obj([
                    ("kpm", opt_num(l.stats.kpm)),
                    ("accuracy", opt_num(l.stats.accuracy)),
                    ("overlapRate", opt_num(l.stats.overlap_rate)),
                    ("durationSeconds", num(l.stats.duration_seconds)),
                ]);
                obj([
                    ("lineIndex", size(l.line_index)),
                    ("words", words),
                    ("segments", segments(&l.segments)),
                    ("laneCount", size(l.lane_count)),
                    ("stats", stats),
                ])
            }),
        ),
        ("maxDisplayMs", num(m.max_display_ms)),
        ("charCorrelationUnavailable", m.char_correlation_unavailable.into()),
    ])
}

fn log(v: &Value) -> RunKeystrokeLog {
    RunKeystrokeLog::from_value(v).expect("log")
}

fn summary(v: &Value) -> WordTimelineSummary {
    let n = |k| opt_number(get(v, k));
    WordTimelineSummary {
        avg_pace: n("avgPace"),
        avg_accuracy: n("avgAccuracy"),
        avg_overlap: n("avgOverlap"),
        avg_hold_ms: n("avgHoldMs"),
    }
}

pub fn dispatch(name: &str, call: &mut Call<'_>) -> Option<Value> {
    let a: Vec<Value> = (0..4).map(|i| call.arg(i).clone()).collect();
    Some(match name {
        "qualifyingHoldMs" => opt_num(qualifying_hold_ms(number(&a[0]), opt_number(&a[1]))),
        "buildWordTimeline" => word_model(&build_word_timeline(&log(&a[0]), call.table)),
        "buildWordTimelineSummary" => {
            let s = build_word_timeline_summary(&parse_word_model(&a[0]));
            obj([
                ("avgPace", opt_num(s.avg_pace)),
                ("avgAccuracy", opt_num(s.avg_accuracy)),
                ("avgOverlap", opt_num(s.avg_overlap)),
                ("avgHoldMs", opt_num(s.avg_hold_ms)),
            ])
        }
        "buildKeystrokeStream" => {
            let keystrokes: Vec<RunKeystroke> =
                array(&a[0]).iter().map(|k| RunKeystroke::from_value(k).expect("keystroke")).collect();
            let s = build_keystroke_stream(&keystrokes, number(&a[1]), number(&a[2]), call.table);
            obj([
                ("keystrokeSegments", list(&s.keystrokes, segment)),
                ("blankSegments", list(&s.blanks, |b| pause("blank", b))),
                ("laneCount", size(s.lane_count)),
                ("maxEndMs", num(s.max_end_ms)),
                ("lastObservedTrueMs", num(s.last_observed_true_ms)),
                ("overlapObserved", opt_num(s.samples.overlap_observed)),
                ("overlapTrue", opt_num(s.samples.overlap_true)),
                ("holdSumMs", opt_num(s.samples.hold_sum_ms)),
                ("holdSamples", opt_num(s.samples.hold_samples)),
            ])
        }
        "computeScoredWordCharCounts" => {
            let word = RunWord::from_value(&a[0]).expect("word");
            computed_scored_word_char_counts(&word, boolean(&a[1]), boolean(&a[2]))
                .map_or(Value::Null, |c| obj([("correct", num(c.correct)), ("incorrect", num(c.incorrect))]))
        }
        "groupWordsIntoLines" => {
            let words: Vec<RunWord> =
                array(&a[0]).iter().map(|w| RunWord::from_value(w).expect("word")).collect();
            let breaks: Vec<usize> = array(&a[1]).iter().map(|n| number(n) as usize).collect();
            list(group_words_into_lines(&words, &breaks), |line| list(line, RunWord::to_value))
        }
        "buildLineTimeline" => {
            build_line_timeline(&log(&a[0]), call.table).map_or(Value::Null, |m| line_model(&m))
        }
        "fillForKeystroke" => {
            let segment = KeystrokeSegment {
                start_ms: 0.0,
                end_ms: 0.0,
                true_start_ms: 0.0,
                lane: 0,
                correct: match get(&a[0], "correct") {
                    Value::Bool(b) => Some(*b),
                    _ => None,
                },
                overlapped: match get(&a[0], "overlapped") {
                    Value::Bool(b) => Some(*b),
                    _ => None,
                },
                open_ended: false,
                label: "".into(),
            };
            let colour = match TimelineFillKind::of(&segment) {
                TimelineFillKind::Normal => "accent",
                TimelineFillKind::Mistake => "danger",
                TimelineFillKind::Overlap => "warning",
                TimelineFillKind::Unjudged | TimelineFillKind::Blank => "content-muted",
                TimelineFillKind::LeadIn => "edge-strong",
            };
            format!("var(--color-{colour})").into()
        }
        "buildTimelineStatItems" => {
            if a[1] == Value::Null {
                return Some(Value::Array(vec![]));
            }
            let saved = (a[0] != Value::Null).then(|| result(&a[0]));
            let items = timeline_stat_items(saved.as_ref(), &summary(&a[1]), &log(&a[2]));
            list(items.into_iter().enumerate(), |(i, item)| {
                // A card's value is a number or a text there; compare the
                // shown text.
                let shown = get(&crate::common::array(call.result)[i], "value");
                let value = match shown {
                    Value::Number(n) if item.value == pipette_js_json::js_string(Some(shown)) => {
                        Value::Number(*n)
                    }
                    _ => item.value.into(),
                };
                obj([
                    ("labelKey", item.label_key.into()),
                    ("value", value),
                    ("descriptionKey", opt(item.description_key)),
                ])
            })
        }
        _ => return None,
    })
}
