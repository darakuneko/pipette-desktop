// SPDX-License-Identifier: GPL-2.0-or-later
//! Results, history, errors and weak spot statistics.

use pipette_js_json::{Object, Value};
use pipette_typing_test::config::{DecayHalfLife, MissWindow, WeakSpotDetailSettings};
use pipette_typing_test::errors::*;
use pipette_typing_test::history::*;
use pipette_typing_test::kana_initial::normalize_kana_initial;
use pipette_typing_test::missed::*;
use pipette_typing_test::results::*;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::run_state::WordResult;
use pipette_typing_test::weak_spot::profile::effective_weak_spot_input_method;
use pipette_typing_test::weak_spot::scoring::*;
use pipette_typing_test::weak_spot::settings::*;
use pipette_typing_test::weak_spot::timing::*;
use pipette_typing_test::words::weighting::WeakSpotInputMethod;
use pipette_typing_test::wpm_daily_trend::aggregate_wpm_by_day;

use crate::common::*;
use crate::input::config;
use crate::{Call, list, map, map_entries, num, obj, opt, opt_num, size};

pub fn result(v: &Value) -> TypingTestResult {
    TypingTestResult::from_value(v).expect("result")
}

pub fn results(v: &Value) -> Vec<TypingTestResult> {
    array(v).iter().map(result).collect()
}

fn word_results(v: &Value) -> Vec<WordResult> {
    array(v).iter().filter_map(WordResult::from_value).collect()
}

fn translate(key: &str) -> String {
    format!("<{key}>")
}

fn counts(c: ErrorClassCounts) -> Value {
    obj([
        ("substitutions", num(c.substitutions)),
        ("omissions", num(c.omissions)),
        ("insertions", num(c.insertions)),
        ("targetChars", num(c.target_chars)),
    ])
}

pub fn scoring(v: &Value) -> ScoringSettings {
    let n = |k| number(get(v, k));
    ScoringSettings {
        miss_threshold: n("missThreshold"),
        slowness_ratio: n("slownessRatio"),
        stall_rate: n("stallRate"),
        stall_multiple: n("stallMultiple"),
        min_timing_samples: n("minTimingSamples"),
    }
}

pub fn detection(v: &Value) -> DetectionSettings {
    DetectionSettings {
        scoring: scoring(v),
        miss_window: MissWindow::from_value(get(v, "missWindow")).expect("window"),
        decay_half_life_days: DecayHalfLife::from_value(get(v, "decayHalfLifeDays")).expect("decay"),
    }
}

fn timing_value(t: Option<TokenTimingStats>) -> Value {
    t.map_or(Value::Null, |t| {
        obj([
            ("n", size(t.n)),
            ("medianIntervalMs", num(t.median_interval_ms)),
            ("stallRate", num(t.stall_rate)),
        ])
    })
}

fn detail_value(d: &MissedCharDetail) -> Value {
    obj([("typedCounts", Value::Object(d.typed_counts.clone())), ("movedOnCount", num(d.moved_on_count))])
}

fn missed_value(details: &MissedDetails) -> Value {
    map(details.iter().map(|(k, d)| (Value::String(k.clone()), detail_value(d))))
}

fn parse_missed(v: &Value) -> MissedDetails {
    map_entries(v)
        .map(|(k, d)| {
            let detail = MissedCharDetail {
                typed_counts: get(d, "typedCounts").as_object().cloned().unwrap_or_default(),
                moved_on_count: number(get(d, "movedOnCount")),
            };
            (js(k), detail)
        })
        .collect()
}

fn intervals_value(intervals: &TokenIntervals) -> Value {
    map(intervals.iter().map(|(k, v)| (Value::String(k.clone()), list(v.iter().copied(), num))))
}

fn parse_intervals(v: &Value) -> TokenIntervals {
    map_entries(v).map(|(k, v)| (js(k), array(v).iter().map(number).collect())).collect()
}

fn resolved_value(s: ResolvedSettings) -> Value {
    s.to_value()
}

fn comparison_value(c: Option<ComparisonStats>) -> Value {
    c.map_or(Value::Null, |c| obj([("wpm", num(c.wpm)), ("kpm", num(c.kpm)), ("accuracy", num(c.accuracy))]))
}

fn weak_opt(v: &Value) -> Option<bool> {
    match get(v, "weakSpotActive") {
        Value::Bool(b) => Some(*b),
        _ => None,
    }
}

fn results_value(items: impl IntoIterator<Item = TypingTestResult>) -> Value {
    list(items, |r| r.to_value())
}

/// The input of `buildTypingTestResult`, run as recorded.
fn build(call: &Call<'_>) -> Value {
    let i = call.arg(0);
    let n = |k| opt_number(get(i, k)).unwrap_or(f64::NAN);
    let empty = Object::new();
    let words = word_results(get(i, "wordResults"));
    let history: Vec<f64> = array(get(i, "wpmHistory")).iter().map(number).collect();
    let config = config(get(i, "config"));
    let name = opt_js(get(i, "fileImportTextName"));
    let hold = get(i, "holdStats");
    build_typing_test_result(ResultInput {
        date: text(get(call.result, "date")).to_owned(),
        run_id: get(i, "runId").as_str(),
        correct_chars: n("correctChars"),
        incorrect_chars: n("incorrectChars"),
        word_count: n("wordCount"),
        wpm: n("wpm"),
        accuracy: n("accuracy"),
        elapsed_ms: n("elapsedMs"),
        config: &config,
        language: text(get(i, "language")),
        wpm_history: &history,
        file_import_text_name: name.as_ref(),
        romaji_active: boolean(get(i, "romajiActive")),
        kana_active: boolean(get(i, "kanaActive")),
        mistakes: get(i, "mistakes").as_object().unwrap_or(&empty),
        total_keystrokes: n("totalKeystrokes"),
        confirmed_chars: n("confirmedChars"),
        kspc_uncomputable: boolean(get(i, "kspcUncomputable")),
        word_results: &words,
        hold_stats: (*hold != Value::Null)
            .then(|| (number(get(hold, "holdSumMs")), number(get(hold, "holdSamples")))),
        weak_spot_training_mode: boolean(get(i, "weakSpotTrainingMode")),
        weak_spot_settings: Some(get(i, "weakSpotSettings").clone()).filter(|v| *v != Value::Null),
    })
    .to_value()
}

pub fn dispatch(name: &str, call: &mut Call<'_>) -> Option<Value> {
    let a: Vec<Value> = (0..6).map(|i| call.arg(i).clone()).collect();
    let n = |i: usize| number(&a[i]);
    Some(match name {
        "computeRawWpm" => num(compute_raw_wpm(n(0), n(1))),
        "computeConsistency" => {
            num(compute_consistency(&array(&a[0]).iter().map(number).collect::<Vec<_>>()))
        }
        "materialLabel" => material_label(text(&a[0]), text(&a[1]), a[2].as_str()).into(),
        "typingTestResultMaterialLabel" => result(&a[0]).material_label().into(),
        "resultKpm" => num(result(&a[0]).kpm()),
        "resultKspc" => opt_num(result(&a[0]).kspc()),
        "resultAvgHoldMs" => opt_num(result(&a[0]).avg_hold_ms()),
        "buildResultNameChips" => {
            list(result_name_chips(&result(&a[0]), &translate, a[2].as_str(), &call.zone), Value::from)
        }
        "configKey" => config_key(&result(&a[0])).into(),
        "isPbForConfig" => is_pb_for_config(&result(&a[0]), &results(&a[1])).into(),
        "trimResults" => {
            let mut rows = results(&a[0]);
            trim_results(&mut rows, n(1) as usize);
            results_value(rows)
        }
        "deriveMode2" => derive_mode2(&config(&a[0])),
        "buildTypingTestResult" => build(call),
        "isValidTypingTestResult" => is_valid_typing_test_result(&a[0]).into(),
        "sanitizeTypingTestResult" => sanitize_typing_test_result(&result(&a[0])).to_value(),

        "cutoffForPeriod" => {
            opt_num(cutoff_for_period(PeriodFilter::parse(text(&a[0])).expect("period"), n(1), &call.zone))
        }
        "filterResultsByPeriod" => results_value(filter_results_by_period(
            &results(&a[0]),
            PeriodFilter::parse(text(&a[1])).expect("period"),
            n(2),
            &call.zone,
        )),
        "computeStats" => {
            let s = compute_stats(&results(&a[0]));
            obj([
                ("bestWpm", num(s.best_wpm)),
                ("avgWpm", num(s.avg_wpm)),
                ("last10Avg", num(s.last10_avg)),
                ("totalTests", size(s.total_tests)),
                ("avgAccuracy", num(s.avg_accuracy)),
            ])
        }
        "getPersonalBests" => {
            map(personal_bests(&results(&a[0])).into_iter().map(|(k, r)| (Value::from(k), r.to_value())))
        }
        "resultConditionKey" => result_condition_key(&result(&a[0])).into(),
        "conditionKey" => condition_key(&config(&a[0]), text(&a[1]), weak_opt(&a[2])).into(),
        "matchingResults" => {
            let pool = results(&a[0]);
            let found =
                matching_results(&pool, &config(&a[1]), text(&a[2]), opt_number(&a[3]), weak_opt(&a[4]));
            list(found, TypingTestResult::to_value)
        }
        "computeComparison" => comparison_value(compute_comparison(
            &results(&a[0]),
            &config(&a[1]),
            text(&a[2]),
            &ComparisonBaseline::from_value(&a[3]).expect("baseline"),
            opt_number(&a[4]),
            weak_opt(&a[5]),
        )),
        "formatConditionLabel" => {
            // A mode without a label answers `undefined` there.
            let label = format_condition_label(&result(&a[0]), &translate);
            opt(Some(label).filter(|l| !l.is_empty()))
        }
        "aggregateWpmByDay" => list(aggregate_wpm_by_day(&results(&a[0]), &call.zone), |p| {
            obj([
                ("dayStartMs", num(p.day_start_ms)),
                ("best", num(p.best)),
                ("worst", num(p.worst)),
                ("avg", num(p.avg)),
                ("count", size(p.count)),
            ])
        }),

        "classifyErrors" => counts(classify_errors(&js(&a[0]), &js(&a[1]))),
        "classifyWordResults" => counts(classify_word_results(&word_results(&a[0]))),
        "errorClassGroup" => error_class_group(&result(&a[0])).map_or(Value::Null, counts),
        "sumErrorClassGroups" => sum_error_class_groups(&results(&a[0])).map_or(Value::Null, counts),
        "buildMissedDetails" => {
            missed_value(&build_missed_details(&RunKeystrokeLog::from_value(&a[0]).expect("log")))
        }
        "mergeMissedDetails" => {
            let runs: Vec<MissedDetails> = array(&a[0]).iter().map(parse_missed).collect();
            missed_value(&merge_missed_details(&runs))
        }
        "aggregateMistakeTotals" => Value::Object(aggregate_mistake_totals(&results(&a[0]))),
        "sortedMistakeEntries" => {
            let entries = sorted_mistake_entries(a[0].as_object().expect("mistakes"));
            let max = opt_number(&a[1]).map_or(MAX_MISTAKE_ENTRIES, |m| m as usize);
            list(entries.into_iter().take(max), |(k, v)| Value::Array(vec![Value::String(k), num(v)]))
        }
        "normalizeKanaInitial" => opt(a[0].as_str().and_then(normalize_kana_initial).map(|c| c.to_string())),

        "median" => num(median(&array(&a[0]).iter().map(number).collect::<Vec<_>>())),
        "shrink" => num(shrink(n(0), n(1), n(2))),
        "computeTokenTimingStats" => {
            let intervals: Vec<f64> = array(&a[0]).iter().map(number).collect();
            timing_value(compute_token_timing_stats(&intervals, n(1), &scoring(&a[2])))
        }
        "evaluateTokenWeakness" => {
            let timing = (a[1] != Value::Null).then(|| TokenTimingStats {
                n: number(get(&a[1], "n")) as usize,
                median_interval_ms: number(get(&a[1], "medianIntervalMs")),
                stall_rate: number(get(&a[1], "stallRate")),
            });
            let v = evaluate_token_weakness(n(0), timing, n(2), &scoring(&a[3]));
            obj([
                ("isWeak", v.is_weak.into()),
                ("missWeak", v.miss_weak.into()),
                ("slowWeak", v.slow_weak.into()),
                ("stallWeak", v.stall_weak.into()),
                ("score", num(v.score)),
            ])
        }
        "resolveWeakSpotSettings" => {
            let raw = (a[0] != Value::Null).then(|| WeakSpotDetailSettings::from_value(&a[0]));
            resolved_value(resolve_weak_spot_settings(raw.as_ref()))
        }
        "pruneWeakSpotSettings" => prune_weak_spot_settings(&WeakSpotDetailSettings::from_value(&a[0]))
            .map_or(Value::Null, |s| s.to_value()),
        "normalizeWeakSpotDetectionSettingsKey" => detection_settings_key(&detection(&a[0])).into(),
        "extractTokenIntervals" => intervals_value(&extract_token_intervals(
            &RunKeystrokeLog::from_value(&a[0]).expect("log"),
            WeakSpotInputMethod::parse(text(&a[1])).expect("method"),
        )),
        "mergeTokenIntervals" => {
            intervals_value(&merge_token_intervals(array(&a[0]).iter().map(parse_intervals)))
        }
        "effectiveWeakSpotInputMethod" => {
            effective_weak_spot_input_method(&config(&a[0]), text(&a[1])).as_str().into()
        }
        _ => return None,
    })
}
