// SPDX-License-Identifier: GPL-2.0-or-later
//! Objects with state: each recorded instance's method calls in order.

use std::collections::BTreeSet;

use pipette_js_json::{JsString, Value};
use pipette_keycodes::KeycodeTable;
use pipette_typing_test::analytics::{AnalyticsEvent, MatrixAction, MatrixPress};
use pipette_typing_test::config::RomajiDetailSettings;
use pipette_typing_test::matrix::latch::MatrixLayerLatch;
use pipette_typing_test::matrix::layers::MatrixKey;
use pipette_typing_test::matrix::press_duration::{FrameObservation, PressDurationTracker, PressStart};
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::romaji::engine::RomajiMatcher;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::run_log::recorder::{FinishMeta, RecordContext, RunLogRecorder};
use pipette_typing_test::run_state::WordResult;
use pipette_typing_test::weak_spot::profile::{MistakeProfileCache, RunLogs};
use pipette_typing_test::words::weighting::WeakSpotInputMethod;

use crate::common::*;
use crate::stats::detection;
use crate::{list, map_entries, num, obj, opt, opt_num, size};

fn key(v: &Value) -> MatrixKey {
    let (row, col) = text(v).split_once(',').expect("row,col");
    (row.parse().expect("row"), col.parse().expect("col"))
}

fn context(v: &Value) -> RecordContext {
    RecordContext {
        typing_test_label: get(v, "typingTestLabel").as_str().map(str::to_owned),
        run_id: get(v, "runId").as_str().map(str::to_owned),
        consent_accepted: boolean(get(v, "consentAccepted")),
        window_focused: boolean(get(v, "windowFocused")),
        kana_input: boolean(get(v, "kanaInput")),
    }
}

fn event(v: &Value) -> AnalyticsEvent {
    let n = |k| number(get(v, k));
    let flag = |k| match get(v, k) {
        Value::Bool(b) => Some(*b),
        _ => None,
    };
    match text(get(v, "kind")) {
        "char" => {
            AnalyticsEvent::Char { key: js(get(v, "key")), ts: n("ts"), repeat: flag("repeat") == Some(true) }
        }
        "matrix" => AnalyticsEvent::Matrix(MatrixPress {
            row: n("row") as u32,
            col: n("col") as u32,
            layer: n("layer") as u32,
            keycode: n("keycode") as u16,
            ts: n("ts"),
            action: get(v, "action").as_str().and_then(MatrixAction::parse),
            overlap: flag("overlap"),
            poll_gap_ms: opt_number(get(v, "pollGapMs")),
            typed_ts: n("ts"),
        }),
        _ => AnalyticsEvent::MatrixRelease {
            row: n("row") as u32,
            col: n("col") as u32,
            layer: n("layer") as u32,
            keycode: n("keycode") as u16,
            ts: n("ts"),
            duration_ms: n("durationMs"),
        },
    }
}

fn thunk(v: &Value) -> Option<JsString> {
    opt_js(get(v, "$thunk"))
}

fn recorder_call(
    recorder: &mut RunLogRecorder,
    method: &str,
    a: &dyn Fn(usize) -> Value,
    table: &KeycodeTable,
) -> Value {
    let n = |i: usize| number(&a(i));
    match method {
        "noteRegistration" => {
            let (expected, mistake) = (a(5), a(6));
            recorder.note_registration(
                &context(&a(0)),
                n(1) as u32,
                n(2) as u32,
                n(3),
                n(4) as usize,
                || thunk(&expected),
                || thunk(&mistake),
            );
            Value::Null
        }
        "noteCharContext" => {
            let correct = match a(4) {
                Value::Bool(b) => Some(b),
                _ => None,
            };
            recorder.note_char_context(&context(&a(0)), n(1) as usize, opt_js(&a(2)), opt_js(&a(3)), correct);
            Value::Null
        }
        "record" => {
            let mut recorded = event(&a(1));
            // When the event was sent, for a press held back.
            if let (AnalyticsEvent::Matrix(press), Some(sent)) = (&mut recorded, opt_number(&a(2))) {
                press.typed_ts = sent;
            }
            recorder.record(&context(&a(0)), &recorded, table);
            Value::Null
        }
        "discard" => {
            recorder.discard();
            Value::Null
        }
        "discardRun" => {
            recorder.discard_run(text(&a(0)));
            Value::Null
        }
        "currentRunHoldStats" => {
            let (sum, samples) = recorder.current_run_hold_stats(text(&a(0)), n(1));
            obj([("holdSumMs", num(sum)), ("holdSamples", num(samples))])
        }
        "finish" => {
            let words: Vec<WordResult> = array(&a(0)).iter().filter_map(WordResult::from_value).collect();
            let m = a(1);
            let in_flight = get(&m, "inFlightWord");
            let meta = FinishMeta {
                wall_offset_ms: 0.0,
                uid: text(get(&m, "uid")).to_owned(),
                run_id: text(get(&m, "runId")).to_owned(),
                started_at_ms: number(get(&m, "startedAtMs")),
                duration_ms: number(get(&m, "durationMs")),
                mode: text(get(&m, "mode")).to_owned(),
                language: text(get(&m, "language")).to_owned(),
                char_correlation_unavailable: boolean(get(&m, "charCorrelationUnavailable")),
                romaji_input: boolean(get(&m, "romajiInput")),
                in_flight_word: (*in_flight != Value::Null)
                    .then(|| (js(get(in_flight, "display")), js(get(in_flight, "typed")))),
                line_breaks: match get(&m, "lineBreaks") {
                    Value::Array(items) => Some(items.iter().map(|b| number(b) as usize).collect()),
                    _ => None,
                },
            };
            recorder.finish(&words, &meta).map_or(Value::Null, |log| log.to_value())
        }
        other => panic!("recorder method {other}"),
    }
}

/// Replays one instance, returning what each call answered.
fn replay_instance(class: &str, instance: &Value, tables: &[KeycodeTable; 2]) -> Vec<Value> {
    let create = get(instance, "create");
    let mut latch = MatrixLayerLatch::new();
    let mut tracker: PressDurationTracker<Value> = PressDurationTracker::new();
    // The frame object the caller holds between the calls of a frame.
    let mut frame = FrameObservation { is_hole: false, gap_ms: None };
    // Whether the matcher was made to show a word-final ん by two keys.
    let double_final_n = array(create).get(1).is_some_and(|o| boolean(get(o, "doubleFinalN")));
    let mut matcher = (class == "createRomajiMatcher").then(|| {
        let options = array(create).get(1).filter(|v| **v != Value::Null);
        let detail = options.map(RomajiDetailSettings::from_value);
        RomajiMatcher::new(&js(&array(create)[0]), detail.as_ref())
    });
    let mut recorder = RunLogRecorder::new();
    let mut cache = MistakeProfileCache::new();
    let mut cached_inputs = String::new();

    array(get(instance, "calls"))
        .iter()
        .map(|call| {
            let method = text(get(call, "method"));
            let args = array(get(call, "args"));
            let a = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
            let n = |i: usize| number(&a(i));
            match class {
                "MatrixLayerLatch" => match method {
                    "latch" => {
                        latch.latch(key(&a(0)), opt_number(&a(1)).map(|l| l as u32));
                        Value::Null
                    }
                    "release" => {
                        latch.release(key(&a(0)));
                        Value::Null
                    }
                    "clear" => {
                        latch.clear();
                        Value::Null
                    }
                    "activeLayers" => list(latch.active_layers(n(0) as u32), num),
                    "displayLayer" => num(latch.display_layer(n(0) as u32)),
                    other => panic!("latch method {other}"),
                },
                "PressDurationTracker" => match method {
                    "onFrame" => {
                        frame = tracker.on_frame(n(0));
                        obj([("isHole", frame.is_hole.into()), ("gapMs", opt_num(frame.gap_ms))])
                    }
                    "registerPress" => {
                        let input = a(0);
                        let start = get(&input, "start");
                        let s = |k| number(get(start, k));
                        let pressed: BTreeSet<MatrixKey> =
                            array(get(&input, "pressed")).iter().map(key).collect();
                        // The recorded frame is the object as the call got
                        // it.
                        let observed = get(&input, "frame");
                        let mut observed = FrameObservation {
                            is_hole: boolean(get(observed, "isHole")),
                            gap_ms: opt_number(get(observed, "gapMs")),
                        };
                        let (overlap, gap) = tracker.register_press(
                            key(get(&input, "key")),
                            PressStart {
                                ts_ms: s("tsMs"),
                                row: s("row") as u32,
                                col: s("col") as u32,
                                layer: s("layer") as u32,
                                keycode: s("keycode") as u16,
                                overlap: None,
                                poll_gap_ms: None,
                            },
                            get(&input, "prepared").clone(),
                            &pressed,
                            &mut observed,
                        );
                        obj([("overlap", opt(overlap)), ("pollGapMs", opt_num(gap))])
                    }
                    "resolveRelease" => {
                        tracker.resolve_release(key(&a(0)), n(1)).map_or(Value::Null, |(prepared, event)| {
                            obj([("prepared", prepared), ("event", event.to_value())])
                        })
                    }
                    "reset" => {
                        tracker.reset();
                        Value::Null
                    }
                    other => panic!("tracker method {other}"),
                },
                "createRomajiMatcher" => {
                    let m = matcher.as_mut().expect("matcher");
                    match method {
                        "acceptChar" => m.accept(text(&a(0))).as_str().into(),
                        "typedRomaji" => m.typed_romaji().into(),
                        "remainingGuide" => m.remaining_guide(double_final_n).into(),
                        "nextGuideChar" => {
                            m.next_guide_char(double_final_n).map_or(Value::Null, Value::String)
                        }
                        "isComplete" => m.is_complete().into(),
                        "isPendingFinalN" => m.is_pending_final_n().into(),
                        "completedKanaCount" => size(m.completed_kana_count()),
                        "currentSegmentCanonicalKey" => opt(m.current_segment_canonical_key()),
                        other => panic!("matcher method {other}"),
                    }
                }
                "RunLogRecorder" => {
                    let table = &tables[usize::from(number(get(call, "protocol")) >= 6.0)];
                    recorder_call(&mut recorder, method, &a, table)
                }
                "createMistakeProfileCache" => {
                    // The TypeScript cache drops its entries when it gets
                    // another history or logs object.
                    let inputs = pipette_js_json::stringify(&Value::Array(vec![a(0), a(1)]));
                    if inputs != cached_inputs {
                        cache.invalidate();
                        cached_inputs = inputs;
                    }
                    let history: Vec<TypingTestResult> =
                        array(&a(0)).iter().filter_map(TypingTestResult::from_value).collect();
                    let logs: RunLogs = map_entries(&a(1))
                        .map(|(id, log)| {
                            (text(id).to_owned(), RunKeystrokeLog::from_value(log).expect("log"))
                        })
                        .collect();
                    let profile = cache.get(
                        &history,
                        &logs,
                        text(&a(2)),
                        WeakSpotInputMethod::parse(text(&a(3))).expect("method"),
                        &detection(&a(4)),
                        number(get(call, "now")),
                    );
                    obj([
                        ("weights", Value::Object(profile.weights)),
                        ("weakTokenCount", size(profile.weak_token_count)),
                        ("topWeakTokens", list(profile.top_weak_tokens, Value::String)),
                    ])
                }
                other => panic!("instance of {other}"),
            }
        })
        .collect()
}

/// The number of method calls replayed, and the mismatches.
pub fn replay(instances: &Value) -> (usize, Vec<String>) {
    let tables = [KeycodeTable::new(5), KeycodeTable::new(6)];
    let mut count = 0;
    let mut failures = Vec::new();
    for (class, list) in instances.as_object().expect("instances").iter() {
        let class = class.to_string_lossy();
        for (index, instance) in array(list).iter().enumerate() {
            let answers = replay_instance(&class, instance, &tables);
            for (at, (call, got)) in array(get(instance, "calls")).iter().zip(answers).enumerate() {
                count += 1;
                let (want, got) = (crate::normalize(get(call, "result")), crate::normalize(&got));
                if want != got {
                    failures.push(format!(
                        "{class} instance {index} call {at} {}\n  want {}\n  got  {}",
                        pipette_js_json::stringify(get(call, "method")),
                        pipette_js_json::stringify(&want),
                        pipette_js_json::stringify(&got),
                    ));
                    break;
                }
            }
        }
    }
    (count, failures)
}
