// SPDX-License-Identifier: GPL-2.0-or-later
//! The key, finger, bigram, ergonomics and heatmap calculations against the
//! recorded calls of the TypeScript modules.

#![allow(clippy::unwrap_used)]

mod common;

use std::collections::{HashMap, HashSet};

use common::view::pairs;
use common::*;
use indexmap::IndexMap;
use pipette_analyze::bigram::{self, PairFingers};
use pipette_analyze::color::{self, Hsl, Theme};
use pipette_analyze::ergonomics::{self, ROW_ORDER};
use pipette_analyze::export::{self, Category};
use pipette_analyze::filters::{
    AggregateMode, AnalyzeFilters, Granularity, HeatmapNormalization, IntervalViewMode, KeyGroupFilter,
    LearningPeriod, WpmViewMode,
};
use pipette_analyze::heatmap::{self, LayerKeycodes, RankingInput};
use pipette_analyze::layer;
use pipette_analyze::learning_curve;
use pipette_analyze::profile;
use pipette_analyze::snapshot::{self, SnapshotSource};
use pipette_analyze::tapping_term;
use pipette_analyze::typist::{self, TypistFeatures};
use pipette_i18n::Catalog;
use pipette_keycodes::SnapshotLabel;
use pipette_layout::ergonomics::FingerType;
use pipette_typing_analytics::bigram_aggregate::{avg_iki_from_hist, percentile_from_hist};
use serde_json::{Value, json};

fn css(color: Hsl) -> String {
    let n = pipette_stats::js::number;
    format!("hsl({}, {}%, {}%)", n(color.h), n(color.s), n(color.l))
}

fn theme(v: &Value) -> Theme {
    if text(v) == "dark" { Theme::Dark } else { Theme::Light }
}

fn fills(map: &IndexMap<String, Hsl>) -> Value {
    map.iter().map(|(pos, c)| (pos.clone(), Value::from(css(*c)))).collect::<serde_json::Map<_, _>>().into()
}

fn pair_fingers(p: PairFingers) -> Value {
    json!({
        "prevFinger": p.prev.map(|f| f.as_str()),
        "currFinger": p.curr.map(|f| f.as_str()),
        "sameKeycode": p.same_keycode,
    })
}

fn optional_protocol(v: &Value) -> Option<i32> {
    v.as_i64().map(|p| p as i32)
}

fn qmk_names(v: &Value) -> Option<HashMap<i64, String>> {
    v.get("$map")?;
    Some(entries(v).iter().map(|(k, id)| (k.as_i64().unwrap(), text(id).to_owned())).collect())
}

fn layer_keycodes(v: &Value) -> LayerKeycodes {
    LayerKeycodes {
        keycodes: entries(&v["keycodes"])
            .iter()
            .map(|(k, id)| (text(k).to_owned(), text(id).to_owned()))
            .collect(),
        label_overrides: entries(&v["labelOverrides"])
            .iter()
            .map(|(k, l)| {
                let label = SnapshotLabel {
                    outer: text(&l["outer"]).to_owned(),
                    inner: text(&l["inner"]).to_owned(),
                    masked: l["masked"].as_bool().unwrap(),
                };
                (text(k).to_owned(), label)
            })
            .collect(),
    }
}

fn layers_keycodes(v: &Value) -> IndexMap<u32, LayerKeycodes> {
    entries(v).iter().map(|(l, k)| (l.as_u64().unwrap() as u32, layer_keycodes(k))).collect()
}

fn layers(v: &Value) -> Vec<u32> {
    list(v).iter().map(|l| l.as_u64().unwrap() as u32).collect()
}

fn groups(v: &Value) -> Vec<Vec<u32>> {
    list(v).iter().map(layers).collect()
}

fn filter(v: &Value) -> KeyGroupFilter {
    KeyGroupFilter::from_name(text(v)).unwrap()
}

fn normalization(v: &Value) -> HeatmapNormalization {
    HeatmapNormalization::from_name(text(v)).unwrap()
}

fn label_json(label: &SnapshotLabel) -> Value {
    json!({"outer": label.outer, "inner": label.inner, "masked": label.masked})
}

#[test]
fn bigram_calculations_match() {
    replay(
        &[
            "analyze-bigram-classes",
            "analyze-bigram-finger",
            "analyze-bigram-format",
            "analyze-bigram-heatmap",
            "analyze-bigram-word-position",
            "analyze-typist-cluster",
        ],
        |call| {
            let table = &call.table;
            let a = |i| call.arg(i);
            Some(match call.function.as_str() {
                "classifyBigram" => {
                    let f = |v: &Value| v.as_str().and_then(FingerType::from_name);
                    json!(bigram::classify_bigram(f(a(0)), f(a(1)), a(2).as_bool().unwrap()))
                }
                "aggregateBigramClasses" => {
                    assert!(call.args.len() < 3 || a(2).is_null());
                    json!(bigram::aggregate_bigram_classes(&bigram_entries(a(0)), &fingers(a(1)), None))
                }
                "classAvgOrNull" => json!(bigram::class_avg_or_none(&hist_total(a(0)))),
                "buildKeycodeFingerMap" => {
                    let snap = snapshot(a(0)).unwrap();
                    let keys = layout(a(1));
                    let map = bigram::build_keycode_finger_map(
                        table,
                        &snap,
                        &keys,
                        assignments(a(2)).as_ref(),
                        optional_protocol(a(3)),
                    );
                    let mut pairs: Vec<_> = map.into_iter().collect();
                    let order: Vec<i64> =
                        entries(&call.result).iter().map(|(k, _)| k.as_i64().unwrap()).collect();
                    pairs.sort_by_key(|(code, _)| order.iter().position(|c| c == code));
                    json!(
                        pairs
                            .into_iter()
                            .map(|(code, f)| (code.to_string(), Value::from(f.as_str())))
                            .collect::<serde_json::Map<_, _>>()
                    )
                }
                "resolvePairFingers" => {
                    pair_fingers(bigram::resolve_pair_fingers(text(a(0)), &fingers(a(1))))
                }
                "resolvePairFingersFromCodes" => pair_fingers(bigram::resolve_pair_fingers_from_codes(
                    a(0).as_i64().unwrap(),
                    a(1).as_i64().unwrap(),
                    &fingers(a(2)),
                )),
                "aggregateFingerPairs" => {
                    json!(bigram::aggregate_finger_pairs(&bigram_entries(a(0)), &fingers(a(1))))
                }
                "bigramPairLabel" => {
                    let names = qmk_names(a(1));
                    json!(
                        bigram::bigram_pair_labels(
                            table,
                            [text(a(0))],
                            names.as_ref(),
                            optional_protocol(a(2)),
                        )
                        .into_iter()
                        .next()
                    )
                }
                "bigramPairLabels" => {
                    let names = qmk_names(a(1));
                    let ids = texts(a(0));
                    json!(bigram::bigram_pair_labels(
                        table,
                        ids.iter().map(String::as_str),
                        names.as_ref(),
                        optional_protocol(a(2)),
                    ))
                }
                "rolloverRatioFromEntry" => {
                    // The function reads two counts, so a test passes only them.
                    let mut entry =
                        json!({"ngramId": "", "count": 0, "hist": [], "avgIki": null, "sd": null});
                    for (key, value) in a(0).as_object().unwrap() {
                        entry[key] = value.clone();
                    }
                    json!(bigram_entry(&entry).rollover_ratio())
                }
                "parseBigramId" => {
                    json!(bigram::parse_bigram_id(text(a(0))).map(|(p, c)| json!({"prev": p, "curr": c})))
                }
                "avgIkiFromHist" => json!(avg_iki_from_hist(&hist(a(0)))),
                "percentileFromHist" => json!(percentile_from_hist(&hist(a(0)), num(a(1)))),
                "avgIkiAtOrAboveThreshold" => {
                    json!(bigram::avg_iki_at_or_above_threshold(&hist(a(0)), num(a(1))))
                }
                "aggregateKeyHeatmap" => {
                    json!(bigram::aggregate_key_matrix(&bigram_entries(a(0)), num(a(1)) as usize))
                }
                "tapKeycodeOf" => json!(bigram::tap_keycode_of(table, a(0).as_i64().unwrap())),
                "classifyWordPosition" => json!(bigram::classify_word_position(
                    table,
                    a(0).as_i64().unwrap(),
                    a(1).as_i64().unwrap(),
                    a(2).as_bool().unwrap_or(true),
                )),
                "aggregateWordPosition" => json!(bigram::aggregate_word_position(
                    table,
                    &bigram_entries(a(0)),
                    optional_protocol(a(1)),
                )),
                "aggregateInWordBigramClasses" => json!(bigram::aggregate_in_word_bigram_classes(
                    table,
                    &bigram_entries(a(0)),
                    &fingers(a(1)),
                    optional_protocol(a(2)),
                )),
                "classifyTypist" => {
                    let o = |key: &str| opt_num(&a(0)[key]);
                    json!(typist::classify_typist(&TypistFeatures {
                        wpm: o("wpm"),
                        iki_ms: o("ikiMs"),
                        left_iki_ms: o("leftIkiMs"),
                        right_iki_ms: o("rightIkiMs"),
                        alternation_iki_ms: o("alternationIkiMs"),
                        substitution_pct: o("substitutionPct"),
                        omission_pct: o("omissionPct"),
                        insertion_pct: o("insertionPct"),
                        kspc: o("kspc"),
                    }))
                }
                "typistIkiFromEntries" => json!(typist::typist_iki_from_entries(&bigram_entries(a(0)))),
                "typistHandIkisFromEntries" => json!(typist::typist_hand_ikis_from_entries(
                    table,
                    &bigram_entries(a(0)),
                    &fingers(a(1)),
                    optional_protocol(a(2)),
                )),
                _ => return None,
            })
        },
    );
}

#[test]
fn ergonomics_layer_and_advisor_calculations_match() {
    replay(
        &[
            "analyze-ergonomics",
            "analyze-ergonomics-curve",
            "analyze-layer-usage",
            "analyze-tapping-term",
            "analyze-tapping-term-cells",
            "analyze-duration",
            "analyze-typing-profile",
        ],
        |call| {
            let table = &call.table;
            let zone = &call.zone;
            let a = |i| call.arg(i);
            let keys =
                |v: &Value| -> HashSet<String> { set_items(v).iter().map(|k| text(k).to_owned()).collect() };
            let layer_counts = |counts: &layer::LayerCounts| json!(counts);
            let counts_of = |v: &Value| -> layer::LayerCounts {
                entries(v).iter().map(|(l, c)| (l.as_u64().unwrap() as u32, num(c))).collect()
            };
            Some(match call.function.as_str() {
                "aggregateErgonomics" => {
                    let keys = layout(a(1));
                    json!(ergonomics::aggregate_ergonomics(
                        &heat_cells(a(0)),
                        &keys.keys,
                        assignments(a(2)).as_ref(),
                    ))
                }
                "buildLearningCurve" => {
                    let input = a(0);
                    let by_pos = entries(&input["ergonomicsByPos"])
                        .iter()
                        .map(|(pos, meta)| {
                            let finger = meta["finger"].as_str().and_then(FingerType::from_name);
                            let meta = pipette_layout::ergonomics::ErgonomicsMeta {
                                finger,
                                hand: finger.map(FingerType::hand),
                                row: meta["row"]
                                    .as_str()
                                    .and_then(|r| ROW_ORDER.iter().copied().find(|c| c.as_str() == r)),
                            };
                            (text(pos).to_owned(), meta)
                        })
                        .collect();
                    let period = LearningPeriod::from_name(text(&input["period"])).unwrap();
                    // Unlike the web app, the crate counts the day a range
                    // starts in (`thresholds.rs`), so a recorded range that
                    // starts after midnight is replayed from the next one.
                    let mut recorded = range(&input["range"]);
                    let midnight = zone.day_start_ms(recorded.from_ms);
                    if midnight < recorded.from_ms {
                        recorded.from_ms = zone.day_start_ms(midnight + 36.0 * 3_600_000.0);
                    }
                    let buckets = learning_curve::build_learning_curve(
                        zone,
                        &by_day_rows(&input["rows"]),
                        recorded,
                        period,
                        &by_pos,
                        opt_num(&input["minSampleKeystrokes"])
                            .unwrap_or(ergonomics::DEFAULT_LEARNING_MIN_SAMPLE),
                    );
                    json!({"period": input["period"], "buckets": buckets})
                }
                "summarizeLearningCurve" => {
                    let buckets: Vec<_> = list(a(0)).iter().map(curve_bucket).collect();
                    json!(learning_curve::summarize_learning_curve(&buckets))
                }
                "aggregateLayerKeystrokes" => {
                    layer_counts(&layer::aggregate_layer_keystrokes(&layer_usage_rows(a(0))))
                }
                "aggregateLayerActivations" => layer_counts(&layer::aggregate_layer_activations(
                    &matrix_rows(a(0)),
                    &snapshot(a(1)).unwrap(),
                    a(2)["excludeLayer"].as_u64().map(|l| l as u32),
                )),
                "buildLayerBars" => json!(layer::build_layer_bars(
                    &layer::aggregate_layer_keystrokes(&layer_usage_rows(a(0))),
                    num(a(1)) as usize,
                    &texts(a(2)),
                    |l| format!("Layer {l}"),
                    a(4)["excludeLayer"].as_u64().map(|l| l as u32),
                )),
                "buildLayerBarsFromCounts" => json!(layer::build_layer_bars(
                    &counts_of(a(0)),
                    num(a(1)) as usize,
                    &texts(a(2)),
                    |l| format!("Layer {l}"),
                    a(4)["excludeLayer"].as_u64().map(|l| l as u32),
                )),
                "clampBelowStrict" => {
                    json!(tapping_term::clamp_below_strict(num(a(0)), num(a(1)), num(a(2))))
                }
                "analyzeTappingTerm" => {
                    let values: Vec<f64> = list(a(0)).iter().map(num).collect();
                    json!(tapping_term::analyze_tapping_term(&values, num(a(1))))
                }
                "tapHoldPositionKeys" => {
                    let found = tapping_term::tap_hold_position_keys(table, &snapshot(a(0)).unwrap());
                    let order: Vec<&str> = set_items(&call.result).iter().map(text).collect();
                    let mut found: Vec<String> = found.into_iter().collect();
                    found.sort_by_key(|k| order.iter().position(|o| o == k));
                    json!(found)
                }
                "selectTapHoldDurationCells" => {
                    let cells = duration_totals(a(1));
                    json!(
                        tapping_term::select_tap_hold_duration_cells(&keys(a(0)), &cells)
                            .into_iter()
                            .map(duration_value)
                            .collect::<Vec<_>>()
                    )
                }
                "selectTapHoldMatrixCells" => {
                    let cells = matrix_rows(a(1));
                    let found = tapping_term::select_tap_hold_matrix_cells(&keys(a(0)), &cells);
                    found
                        .into_iter()
                        .map(|c| {
                            json!({"layer": c.layer, "row": c.row, "col": c.col,
                                "count": c.count, "tap": c.tap, "hold": c.hold})
                        })
                        .collect()
                }
                "sumDurationTotals" => {
                    json!(pipette_analyze::duration::sum_duration_totals(&duration_totals(a(0))))
                }
                "profileWindow" => json!(profile::profile_window(zone, text(a(0)))),
                "classifySpeed" => json!(profile::classify_speed(&daily_rows(a(0)))),
                "classifyHandBalance" => {
                    json!(profile::classify_hand_balance(&bigram_entries(a(0)), &fingers(a(1))))
                }
                "classifyHandBalanceFromPairs" => {
                    json!(profile::classify_hand_balance_from_pairs(&pairs(a(0))))
                }
                "classifySfb" => json!(profile::classify_sfb(&bigram_entries(a(0)), &fingers(a(1)))),
                "classifySfbFromPairs" => json!(profile::classify_sfb_from_pairs(&pairs(a(0)))),
                "classifyFatigue" => {
                    json!(profile::classify_fatigue(zone, &minute_rows(a(0)), range(a(1))))
                }
                _ => return None,
            })
        },
    );
}

#[test]
fn heatmap_calculations_match() {
    replay(&["key-heatmap-helpers"], |call| {
        let table = &call.table;
        let a = |i| call.arg(i);
        Some(match call.function.as_str() {
            "groupOf" => json!(heatmap::group_of(&groups(a(0)), a(1).as_u64().unwrap() as u32)),
            "buildLayerKeycodes" => {
                let found = heatmap::build_layer_keycodes(
                    table,
                    &snapshot(a(0)).unwrap(),
                    a(1).as_u64().unwrap() as u32,
                );
                json!({
                    "keycodes": found.keycodes,
                    "labelOverrides": found
                        .label_overrides
                        .iter()
                        .map(|(k, l)| (k.clone(), label_json(l)))
                        .collect::<serde_json::Map<_, _>>(),
                })
            }
            "layoutPositions" => {
                let parsed = pipette_layout::KeyboardLayout { keys: layout(&a(0)["keys"]).keys };
                json!(snapshot::SnapshotLayout::from_layout(&parsed).positions())
            }
            "makeScale" => Value::Object([("$fn".to_owned(), Value::Bool(true))].into_iter().collect()),
            "sumAndNormalizeGroupCells" => json!(heatmap::sum_and_normalize_group_cells(
                &layers(a(0)),
                &layer_cells(a(1)),
                range(a(2)),
                normalization(a(3)),
            )),
            "filterCellsByGroup" => {
                let keycodes =
                    entries(a(1)).iter().map(|(k, id)| (text(k).to_owned(), text(id).to_owned())).collect();
                json!(heatmap::filter_cells_by_group(table, &heat_cells(a(0)), &keycodes, filter(a(2))))
            }
            "buildGroupRankings" => {
                let cells = layer_cells(a(1));
                let keycodes = layers_keycodes(a(2));
                let positions = texts(a(3));
                json!(heatmap::build_group_rankings(
                    table,
                    &layers(a(0)),
                    &RankingInput {
                        layer_cells: &cells,
                        layer_keycodes: &keycodes,
                        positions: &positions,
                        range: range(a(4)),
                        normalization: normalization(a(5)),
                        aggregate_mode: AggregateMode::from_name(text(a(6))).unwrap(),
                        key_group_filter: filter(a(7)),
                        limit: num(a(8)),
                    },
                ))
            }
            "buildKeycodeSpeedMap" => {
                let map = heatmap::build_keycode_speed_map(&bigram_entries(a(0)));
                let found: Vec<Value> = map.iter().map(|(k, v)| json!([k, v])).collect();
                let expected: Vec<Value> = entries(&call.result).iter().map(|(k, v)| json!([k, v])).collect();
                check(&Value::from(expected), found, call.context());
                untagged(&call.result)
            }
            "buildSpeedFillByPos" => {
                let intensity: IndexMap<i64, f64> =
                    entries(a(2)).iter().map(|(k, v)| (k.as_i64().unwrap(), num(v))).collect();
                let positions = texts(a(1));
                fills(&heatmap::build_speed_fill_by_pos(
                    table,
                    &layer_keycodes(a(0)),
                    &positions,
                    &intensity,
                    filter(a(3)),
                    theme(a(4)),
                    optional_protocol(a(5)),
                ))
            }
            "buildSpeedRanking" => {
                let speeds = entries(a(0))
                    .iter()
                    .map(|(k, v)| {
                        let stat =
                            heatmap::KeySpeedStat { avg_iki: num(&v["avgIki"]), count: num(&v["count"]) };
                        (k.as_i64().unwrap(), stat)
                    })
                    .collect();
                let names = qmk_names(a(4));
                json!(heatmap::build_speed_ranking(
                    table,
                    &speeds,
                    filter(a(1)),
                    num(a(2)),
                    optional_protocol(a(3)),
                    names.as_ref(),
                ))
            }
            "durationCellKey" => json!(heatmap::cell_key(num(a(0)), text(a(1)))),
            "buildCellDurationStats" => {
                json!(heatmap::build_cell_duration_stats(&duration_totals(a(0))))
            }
            "buildDurationFillByPos" => {
                let positions = texts(a(2));
                fills(&heatmap::build_duration_fill_by_pos(
                    a(0).as_u64().unwrap() as u32,
                    &layer_keycodes(a(1)),
                    &positions,
                    &numbers_of_plain(a(3)),
                    filter(a(4)),
                    theme(a(5)),
                ))
            }
            "buildDurationRanking" => json!(heatmap::build_duration_ranking(
                table,
                &duration_totals(a(0)),
                &layers_keycodes(a(1)),
                filter(a(2)),
                num(a(3)),
            )),
            "toggleLayerSelection" => json!(
                heatmap::toggle_layer_selection(&layers(a(0)), &groups(a(1)), a(2).as_u64().unwrap() as u32,)
                    .map(|r| json!({
                        "patch": {"selectedLayers": r.selected_layers, "groups": r.groups},
                        "clearMergeCandidate": r.clear_merge_candidate,
                    }))
            ),
            "resolveKeyboardClick" => {
                let found = heatmap::resolve_keyboard_click(
                    &groups(a(0)),
                    a(1).as_u64().unwrap() as u32,
                    a(2).as_u64().map(|l| l as u32),
                );
                let mut out = serde_json::Map::new();
                if let Some(groups) = found.groups {
                    out.insert("patch".into(), json!({"groups": groups}));
                }
                out.insert("mergeCandidate".into(), json!(found.merge_candidate));
                out.into()
            }
            _ => return None,
        })
    });
}

fn numbers_of_plain(v: &Value) -> IndexMap<String, f64> {
    entries(v).iter().map(|(k, n)| (text(k).to_owned(), num(n))).collect()
}

fn curve_bucket(v: &Value) -> learning_curve::LearningCurveBucket {
    let o = |key: &str| or_zero(&v[key]);
    learning_curve::LearningCurveBucket {
        bucket_start_ms: o("bucketStartMs"),
        total_keystrokes: o("totalKeystrokes"),
        finger_counts: {
            let mut counts = ergonomics::FingerCounts::default();
            for (finger, n) in entries(&v["fingerCounts"]) {
                counts.add(FingerType::from_name(text(&finger)).unwrap(), num(&n));
            }
            counts
        },
        hand_counts: ergonomics::HandCounts {
            left: num(&v["handCounts"]["left"]),
            right: num(&v["handCounts"]["right"]),
        },
        row_counts: {
            let mut counts = ergonomics::RowCounts::default();
            for row in ROW_ORDER {
                counts.add(row, num(&v["rowCounts"][row.as_str()]));
            }
            counts
        },
        unmapped_finger_keystrokes: o("unmappedFingerKeystrokes"),
        finger_load_deviation: o("fingerLoadDeviation"),
        hand_balance: o("handBalance"),
        home_row_stay: o("homeRowStay"),
        overall: o("overall"),
        qualified: v["qualified"].as_bool().unwrap(),
    }
}

fn export_filters(v: &Value) -> AnalyzeFilters {
    let mut f = AnalyzeFilters::defaults("2026-03");
    let h = &v["heatmap"];
    f.heatmap.normalization = normalization(&h["normalization"]);
    f.heatmap.aggregate_mode = AggregateMode::from_name(text(&h["aggregateMode"])).unwrap();
    f.heatmap.key_group_filter = filter(&h["keyGroupFilter"]);
    f.heatmap.frequent_used_n = num(&h["frequentUsedN"]);
    let granularity = |v: &Value| opt_num(v).map_or(Granularity::Auto, Granularity::Ms);
    f.wpm.view_mode = WpmViewMode::from_name(text(&v["wpm"]["viewMode"])).unwrap();
    f.wpm.granularity = granularity(&v["wpm"]["granularity"]);
    f.interval.view_mode = IntervalViewMode::from_name(text(&v["interval"]["viewMode"])).unwrap();
    f.activity.metric =
        pipette_analyze::filters::ActivityMetric::from_name(text(&v["activity"]["metric"])).unwrap();
    f.layer.base_layer = num(&v["layer"]["baseLayer"]) as u32;
    let l = &v["layoutComparison"];
    f.layout_comparison.source_layout_id = text(&l["sourceLayoutId"]).to_owned();
    f.layout_comparison.target_layout_id = l["targetLayoutId"].as_str().map(str::to_owned);
    f
}

#[test]
fn snapshot_export_and_colour_calculations_match() {
    let catalog = Catalog::english();
    replay(
        &[
            "analyze-snapshot-codes",
            "keymap-snapshot-builder",
            "analyze-export-helpers",
            "chart-palette",
            "finger-colors",
        ],
        |call| {
            let table = &call.table;
            let zone = &call.zone;
            let a = |i| call.arg(i);
            Some(match call.function.as_str() {
                "compactLayerOp" => json!(snapshot::compact_layer_op(text(a(0)))),
                "decodeSnapshotQmkId" => json!(snapshot::decode_snapshot_qmk_id(table, text(a(0)))),
                "snapshotCodeLabel" => json!(snapshot::snapshot_code_label(table, text(a(0)))),
                "buildSnapshotQmkByCode" => {
                    let snap = snapshot::KeymapSnapshot::from_value(&js(a(0))).unwrap();
                    let snap = snapshot::KeymapSnapshot { vial_protocol: optional_protocol(a(1)), ..snap };
                    let found = snapshot::build_snapshot_qmk_by_code(table, &snap);
                    let found: serde_json::Map<String, Value> =
                        found.into_iter().map(|(k, v)| (k.to_string(), v.into())).collect();
                    found.into()
                }
                "buildKeymapSnapshot" => {
                    let kb = a(0);
                    // The recorded keys are parsed ones, so they are read back
                    // as a stored layout's. A test's layout without keys is one
                    // the app cannot make; it has none here.
                    let keyless = !kb["layout"].is_null() && kb["layout"]["keys"].is_null();
                    let layout = (!kb["layout"].is_null()).then(|| pipette_layout::KeyboardLayout {
                        keys: if keyless { Vec::new() } else { common::layout(&kb["layout"]["keys"]).keys },
                    });
                    let codes: HashMap<String, i64> = entries(&kb["keymap"])
                        .iter()
                        .map(|(k, v)| (text(k).to_owned(), v.as_i64().unwrap()))
                        .collect();
                    let built = snapshot::build_keymap_snapshot(
                        &SnapshotSource {
                            uid: text(&kb["uid"]),
                            product_name: kb["definition"]["name"].as_str().unwrap_or_default(),
                            layers: num(&kb["layers"]) as usize,
                            rows: num(&kb["rows"]) as usize,
                            cols: num(&kb["cols"]) as usize,
                            layout: layout.as_ref(),
                            vial_protocol: num(&kb["vialProtocol"]) as i32,
                        },
                        table,
                        |l, r, c| codes.get(&format!("{l},{r},{c}")).copied(),
                        opt_num(a(1)).unwrap_or(0.0),
                    );
                    let mut built = built.map_or(Value::Null, |v| from_js(&v));
                    if keyless && !built.is_null() {
                        built["layout"] = untagged(&kb["layout"]);
                    }
                    built
                }
                "formatLocalCompact" => json!(export::format_local_compact(zone, num(a(0)))),
                "sanitizeKeyboardName" => json!(export::sanitize_keyboard_name(text(a(0)))),
                "specificsFor" => {
                    let category = export::CATEGORIES
                        .iter()
                        .copied()
                        .find(|c: &Category| c.as_str() == text(a(0)))
                        .unwrap();
                    let overrides = a(1)["fingerOverrides"].as_object().map_or(0, serde_json::Map::len);
                    let mut filters = export_filters(a(1));
                    // The context's interval granularity is the WPM tab's,
                    // which the interval tab shares.
                    if category == Category::Interval {
                        filters.wpm.granularity = opt_num(&a(1)["interval"]["granularity"])
                            .map_or(Granularity::Auto, Granularity::Ms);
                    }
                    json!(export::specifics_for(&catalog, category, &filters, overrides, |id| (id
                        == "qwerty")
                        .then(|| "QWERTY".to_owned()),))
                }
                "paletteColorFromIntensity" => json!(
                    color::palette_color_from_intensity(opt_num(a(0)).unwrap_or(f64::NAN), theme(a(1)))
                        .map(css)
                ),
                "chartSeriesColor" => {
                    json!(css(color::chart_series_color(num(a(0)), num(a(1)), theme(a(2)))))
                }
                "fingerColor" => {
                    json!(css(color::finger_color(FingerType::from_name(text(a(0))).unwrap(), theme(a(1)))))
                }
                _ => return None,
            })
        },
    );
}
