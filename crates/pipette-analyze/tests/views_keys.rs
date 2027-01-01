// SPDX-License-Identifier: GPL-2.0-or-later
//! What the key, finger and layout views draw from the seeded dataset, and the
//! texts of the dialogs and the screen, against what was recorded once from
//! the earlier app.

#![allow(clippy::unwrap_used)]

mod common;

use common::view::*;
use common::*;
use pipette_analyze::bigram::{self, FingerSort, RankingNames, SortState};
use pipette_analyze::color::{Color, Hsl, Rgba, Theme};
use pipette_analyze::duration::{duration_bars, duration_items, sum_duration_totals};
use pipette_analyze::ergonomics::{self, HeatmapByCell, finger_assignment_keys};
use pipette_analyze::export;
use pipette_analyze::filters::{
    AggregateMode, HeatmapNormalization, KeyGroupFilter, LayerViewMode, LearningPeriod,
};
use pipette_analyze::heatmap::{self, LayerCells, LayerKeycodes, RankingInput};
use pipette_analyze::layer::{self, LayerChartInput};
use pipette_analyze::layout_comparison;
use pipette_analyze::learning_curve;
use pipette_analyze::streak::{self, GoalPair, GoalSettings};
use pipette_analyze::tapping_term::{self, ConnectedTappingTerm};
use pipette_stats::RangeMs;
use pipette_typing_analytics_db::MatrixCounts;
use serde_json::{Map, Value, json};

fn all_layer_cells(d: &Data) -> LayerCells {
    list(&d.raw["layerCells"]).iter().enumerate().map(|(i, c)| (i as u32, heat_cells(c))).collect()
}

fn ergonomics_view(d: &Data, call: &Call) {
    let layers: indexmap::IndexMap<u32, HeatmapByCell> = all_layer_cells(d);
    let merged = ergonomics::merge_layer_heatmaps(&layers);
    let aggregation = ergonomics::aggregate_ergonomics(&merged, d.snapshot.keys(), Some(&d.fingers));
    let charts = ergonomics::ergonomics_charts(&d.catalog, LOCALE, &aggregation);
    let count = |index, bars: &[ergonomics::CountBar]| {
        check_rows(call, index, &["label", "value"], json!(bars));
        check_tooltips(call, index, bars.iter().map(|b| tooltip(&b.tooltip)));
    };
    let pyramid = |index, pyramid: &ergonomics::Pyramid| {
        check_rows(call, index, &["category", "left", "right"], json!(pyramid.bars));
        check_tooltips(call, index, pyramid.bars.iter().map(|b| tooltip(&b.tooltip)));
        check_ticks(call, index, 0, |v| ergonomics::pyramid_tick_label(LOCALE, v));
    };
    count(0, &charts.hand);
    pyramid(1, &charts.finger_pyramid);
    count(2, &charts.row);
    pyramid(3, &charts.row_pyramid);
}

fn learning_view(d: &Data, call: &Call) {
    let (catalog, zone) = (&d.catalog, &d.zone);
    let period = LearningPeriod::from_name(text(&call.arg_object()["period"])).unwrap();
    let by_pos = pipette_layout::ergonomics::build_ergonomics_by_pos(d.snapshot.keys())
        .into_iter()
        .map(|(pos, meta)| (pipette_layout::pos_key(f64::from(pos.row), f64::from(pos.col)), meta))
        .collect();
    let range = RangeMs::new(d.now - 80.0 * DAY_MS, d.now);
    let rows = by_day_rows(&d.raw["byDay"]);
    let buckets = learning_curve::build_learning_curve(zone, &rows, range, period, &by_pos, 1000.0);
    check_rows(
        call,
        0,
        &["bucketStartMs", "totalKeystrokes", "overall", "handBalance", "homeRowStay", "qualified"],
        json!(buckets),
    );
    check_tooltips(
        call,
        0,
        buckets.iter().map(|b| {
            let tip = learning_curve::learning_tooltip(catalog, LOCALE, zone, b);
            tooltip(&tip)
        }),
    );
    check_ticks(call, 0, 0, |ms| learning_curve::learning_axis_label(zone, ms, period));
    check_ticks(call, 0, 1, learning_curve::format_score);
    let cards: Vec<Vec<String>> = learning_curve::learning_cards(catalog, &buckets)
        .into_iter()
        .map(|c| [Some(c.label), Some(c.value), c.delta].into_iter().flatten().collect())
        .collect();
    check(&call.result["extra"]["cards"], cards, call.context());
}

fn layer_view(d: &Data, call: &Call) {
    let usage = layer_usage_rows(&d.raw["layerUsage"]);
    let cells = matrix_rows(&d.raw["cells"]);
    let names = texts(&d.raw["layerNames"]);
    let chart_data = layer::layer_chart(
        &d.catalog,
        LOCALE,
        &LayerChartInput {
            view_mode: LayerViewMode::from_name(text(&call.arg_object()["viewMode"])).unwrap(),
            rows: &usage,
            cells: &cells,
            snapshot: Some(&d.snapshot),
            layer_names: &names,
            base_layer: 0,
        },
    );
    check_rows(call, 0, &["layer", "label", "axisLabel", "value"], json!(chart_data.bars));
    let height = layer::layer_chart_height(chart_data.bars.len());
    let height = format!("{}px", pipette_stats::js::number(height));
    check(&call.result["extra"]["height"], [height], call.context());
    check_tooltips(call, 0, chart_data.tooltips.iter().map(tooltip));
}

fn duration_view(d: &Data, call: &Call) {
    let totals = sum_duration_totals(&duration_totals(&d.raw["duration"]));
    check_items(call, &duration_items(&d.catalog, LOCALE, &totals));
    let bars = duration_bars(&d.catalog, LOCALE, Theme::Dark, &totals);
    check_rows(call, 0, &["label", "count"], json!(bars));
    check_tooltips(call, 0, bars.iter().map(|b| tooltip(&b.tooltip)));
    check_fills(call, 0, bars.iter().map(|b| Color::Hsl(b.color)));
}

fn tapping_term_view(d: &Data, call: &Call) {
    let params = call.arg_object();
    let term = ConnectedTappingTerm {
        term_ms: num(&params["termMs"]),
        reported: params["reported"].as_bool().unwrap(),
    };
    let keys = tapping_term::tap_hold_position_keys(&d.table, &d.snapshot);
    let durations = duration_totals(&d.raw["duration"]);
    let totals = sum_duration_totals(tapping_term::select_tap_hold_duration_cells(&keys, &durations));
    let cells = matrix_rows(&d.raw["cells"]);
    let (tap, hold) = tapping_term::select_tap_hold_matrix_cells(&keys, &cells)
        .iter()
        .fold((0.0, 0.0), |(tap, hold), c| (tap + c.tap, hold + c.hold));
    let advice = tapping_term::analyze_tapping_term(&totals.hist, term.term_ms);
    let card = tapping_term::tapping_term_card(&d.catalog, LOCALE, term, &advice, &totals, tap, hold);
    check_items(call, &card.items);
    check(&call.result["extra"]["text"], [card.verdict, card.note], call.context());
}

fn bigrams_view(d: &Data, call: &Call) {
    let catalog = &d.catalog;
    let params = call.arg_object();
    let has_snapshot = params["hasSnapshot"].as_bool().unwrap();
    let snapshot = has_snapshot.then_some(&d.snapshot);
    let entries = bigram_entries(&d.raw["bigrams"]);
    let threshold = num(&params["pairIntervalThresholdMs"]);
    let fingers = bigram::snapshot_finger_map(&d.table, snapshot, Some(&d.fingers));
    let protocol = snapshot.and_then(|s| s.vial_protocol);
    let qmk_by_code = snapshot.map(|s| pipette_analyze::snapshot::build_snapshot_qmk_by_code(&d.table, s));
    let names = RankingNames { table: &d.table, qmk_by_code: qmk_by_code.as_ref(), vial_protocol: protocol };
    let top = bigram::top_ranking(LOCALE, &names, &entries, num(&params["topLimit"]), SortState::TOP);
    let slow =
        bigram::slow_ranking(LOCALE, &names, &entries, num(&params["slowLimit"]), threshold, SortState::SLOW);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let header = |columns: &[&str]| columns.iter().map(|c| (*c).to_owned()).collect::<Vec<_>>();
    rows.push(header(&["#", "Pair", "Count ▼", "Avg IKI", "SD", "Rollover"]));
    for (i, r) in top.iter().enumerate() {
        let c = &r.cells;
        rows.push(vec![
            (i + 1).to_string(),
            r.label.clone(),
            c.count.clone(),
            c.avg_iki.clone(),
            c.sd.clone(),
            c.rollover.clone(),
        ]);
    }
    rows.push(header(&["#", "Pair", "Count", "Avg IKI ▼", "SD", "p95 IKI", "Rollover"]));
    for (i, r) in slow.iter().enumerate() {
        let c = &r.cells;
        rows.push(vec![
            (i + 1).to_string(),
            r.label.clone(),
            c.count.clone(),
            c.avg_iki.clone(),
            c.sd.clone(),
            c.p95.clone(),
            c.rollover.clone(),
        ]);
    }

    let classes = bigram::aggregate_bigram_classes(&entries, &fingers, None);
    let words = bigram::aggregate_word_position(&d.table, &entries, protocol);
    let table = bigram::classes_table(catalog, LOCALE, &classes, &words, has_snapshot);
    let extra = &call.result["extra"];
    let expected: Vec<Value> = list(&extra["tables"]).to_vec();
    let ranking_rows = rows.len();
    check(&Value::from(expected[..ranking_rows].to_vec()), &rows, call.context());

    let mut class_rows: Vec<Vec<String>> = vec![header(&["Class", "Avg IKI", "Count"])];
    let row = |r: &bigram::ClassRow| vec![r.name.clone(), r.avg.clone(), r.count.clone()];
    if let Some(hands) = &table.hand_usage {
        class_rows.push(header(&["Hand usage"]));
        class_rows.extend(hands.iter().map(row));
    }
    if let Some(note) = &table.hand_usage_note {
        class_rows.push(header(&["Hand usage"]));
        class_rows.push(vec![note.clone()]);
    }
    class_rows.push(header(&["Word position"]));
    class_rows.extend(table.word_position.iter().map(row));
    check(&Value::from(expected[ranking_rows..].to_vec()), class_rows, call.context());

    let mut notes = Vec::new();
    notes.extend(table.coverage.clone());
    notes.push(table.delta_left.clone());
    notes.push(table.delta_right.clone());
    notes.push(table.delta_initiation.clone());
    notes.extend(table.excluded_note.clone());
    check(&extra["notes"], notes, call.context());

    let bars = bigram::finger_bars(
        catalog,
        LOCALE,
        &entries,
        &fingers,
        num(&params["fingerLimit"]),
        FingerSort::Desc,
        threshold,
    );
    if has_snapshot {
        check_rows(call, 0, &["id", "label", "value", "count"], json!(bars));
        check_tooltips(call, 0, bars.iter().map(|b| tooltip(&b.tooltip)));
    } else {
        assert!(list(&call.result["charts"]).is_empty());
        assert!(bigram::finger_bars_note(catalog, false, bars.len()).is_some());
    }
}

fn heatmap_view(d: &Data, call: &Call) {
    let params = call.arg_object();
    let table = &d.table;
    let selected: Vec<u32> =
        list(&params["selectedLayers"]).iter().map(|l| l.as_u64().unwrap() as u32).collect();
    let group = selected.clone();
    let filter = KeyGroupFilter::from_name(text(&params["keyGroupFilter"])).unwrap();
    let normalization = HeatmapNormalization::from_name(text(&params["normalization"])).unwrap();
    let limit = num(&params["frequentUsedN"]);
    let layer_cells = all_layer_cells(d);
    let keycodes: indexmap::IndexMap<u32, LayerKeycodes> =
        selected.iter().map(|&l| (l, heatmap::build_layer_keycodes(table, &d.snapshot, l))).collect();
    let positions = d.snapshot.layout.as_ref().unwrap().positions();
    let entries = bigram_entries(&d.raw["bigrams"]);
    let durations = duration_totals(&d.raw["duration"]);
    let extra = &call.result["extra"];
    let keyboards = list(&extra["keyboards"]);
    let mode = text(&params["mode"]);

    // The cells of every ranking row: place, key and what follows it.
    let ranking: Vec<Vec<String>> = list(&extra["ranking"])
        .iter()
        .filter(|row| list(row).len() > 2)
        .map(texts)
        .filter(|row| !row[0].is_empty() && row[0] != "Key")
        .collect();
    let expected: Vec<Vec<String>> = if mode == "speed" {
        let speeds = heatmap::build_keycode_speed_map(&entries);
        let intensity = heatmap::normalize_avg_intensity(&speeds, |s| s.avg_iki);
        for (keyboard, &layer) in keyboards.iter().zip(&selected) {
            let fills = heatmap::build_speed_fill_by_pos(
                table,
                &keycodes[&layer],
                &positions,
                &intensity,
                filter,
                Theme::Dark,
                d.snapshot.vial_protocol,
            );
            check_colors(&keyboard["keyColors"], &fills, call);
        }
        let by_code = pipette_analyze::snapshot::build_snapshot_qmk_by_code(table, &d.snapshot);
        heatmap::build_speed_ranking(table, &speeds, filter, limit, d.snapshot.vial_protocol, Some(&by_code))
            .iter()
            .enumerate()
            .map(|(i, e)| {
                vec![
                    (i + 1).to_string(),
                    e.key_label.clone(),
                    format!("{} ms", pipette_stats::js::number(pipette_stats::js::round(e.avg_iki))),
                    pipette_stats::locale::number(LOCALE, e.count),
                ]
            })
            .collect()
    } else if mode == "duration" {
        let stats = heatmap::build_cell_duration_stats(&durations);
        let intensity = heatmap::normalize_avg_intensity(&stats, |s| s.avg_ms);
        for (keyboard, &layer) in keyboards.iter().zip(&selected) {
            let fills = heatmap::build_duration_fill_by_pos(
                layer,
                &keycodes[&layer],
                &positions,
                &intensity,
                filter,
                Theme::Dark,
            );
            check_colors(&keyboard["keyColors"], &fills, call);
        }
        heatmap::build_duration_ranking(table, &durations, &keycodes, filter, limit)
            .iter()
            .enumerate()
            .map(|(i, e)| {
                vec![
                    (i + 1).to_string(),
                    e.key_label.clone(),
                    format!("{} ms", pipette_stats::js::number(pipette_stats::js::round(e.avg_ms))),
                    pipette_stats::locale::number(LOCALE, e.count),
                ]
            })
            .collect()
    } else {
        // Each layer has its own keyboard of its own counts; a bonded group
        // shares one ranking.
        for (keyboard, &layer) in keyboards.iter().zip(&selected) {
            let cells =
                heatmap::sum_and_normalize_group_cells(&[layer], &layer_cells, d.range, normalization);
            let cells = heatmap::filter_cells_by_group(table, &cells, &keycodes[&layer].keycodes, filter);
            // The recorded pairs compare by key: their order only follows the
            // rows of the dataset.
            let expected: Map<String, Value> =
                list(&keyboard["cells"]).iter().map(|p| (text(&p[0]).to_owned(), p[1].clone())).collect();
            check(&expected.into(), &cells, call.context());
            let (max_total, max_tap) = heatmap::heatmap_maxima(&cells);
            check(&keyboard["maxTotal"], max_total, call.context());
            check(&keyboard["maxTap"], max_tap, call.context());
        }
        let input = RankingInput {
            layer_cells: &layer_cells,
            layer_keycodes: &keycodes,
            positions: &positions,
            range: d.range,
            normalization,
            aggregate_mode: AggregateMode::from_name(text(&params["aggregateMode"])).unwrap(),
            key_group_filter: filter,
            limit,
        };
        heatmap::build_group_rankings(table, &group, &input)
            .iter()
            .map(|e| {
                // The rank is a cell of the row around these.
                vec![
                    e.key_label.clone(),
                    e.layer_label.clone(),
                    e.matrix_label.clone(),
                    heatmap::format_ranking_count(LOCALE, e.count, normalization),
                ]
            })
            .collect()
    };
    // A row's own cells follow the line that holds their joined text.
    let rows: Vec<Vec<String>> = ranking.into_iter().filter(|r| r.len() > 2).collect();
    check(&json!(rows), expected, call.context());
}

#[track_caller]
fn check_colors(expected: &Value, fills: &indexmap::IndexMap<String, Hsl>, call: &Call) {
    let found: Vec<Value> = fills.iter().map(|(pos, c)| json!([pos, css(Color::Hsl(*c))])).collect();
    let found = if expected.is_null() && found.is_empty() { Value::Null } else { found.into() };
    check(expected, found, call.context());
}

fn comparison_view(d: &Data, call: &Call) {
    let catalog = &d.catalog;
    let targets = layout_comparison::comparison_targets(&js(&json!({"targets": d.raw["comparison"]})));
    let mut expected_rows = vec![
        vec!["Metric", "Current", "Colemak", "empty"].into_iter().map(str::to_owned).collect::<Vec<_>>(),
    ];
    for section in layout_comparison::metric_table(catalog, &targets) {
        expected_rows.push(vec![section.title]);
        for (label, cells) in section.rows {
            expected_rows.push([vec![label], cells].concat());
        }
    }
    check(&call.result["extra"]["tables"], expected_rows, call.context());
    let bars = layout_comparison::finger_diff_bars(catalog, &targets[0], &targets[1]);
    check_rows(call, 0, &["finger", "label", "diff"], json!(bars));
    check_tooltips(call, 0, bars.iter().map(|b| tooltip(&b.tooltip)));
    check_fills(call, 0, bars.iter().map(|b| b.color));
    check_ticks(call, 0, 1, layout_comparison::diff_tick_label);
    let layout = d.snapshot.layout.as_ref().unwrap();
    let mut colors: Vec<Value> = layout_comparison::heatmap_diff_colors(&targets[0], &targets[1], layout)
        .into_iter()
        .map(|(pos, c)| json!([pos, css(Color::Rgba(c))]))
        .collect();
    colors.sort_by_key(Value::to_string);
    let mut expected = list(&call.result["extra"]["colors"][0]).to_vec();
    expected.sort_by_key(Value::to_string);
    check(&Value::from(expected), colors, call.context());
}

#[test]
fn views_match() {
    let (d, views) = load();
    for call in views.iter().filter(|c| KEY_VIEWS.contains(&c.function.as_str())) {
        match call.function.as_str() {
            "ergonomics" => ergonomics_view(&d, call),
            "learning" => learning_view(&d, call),
            "layer" => layer_view(&d, call),
            "duration" => duration_view(&d, call),
            "tapping-term" => tapping_term_view(&d, call),
            "bigrams" => bigrams_view(&d, call),
            "heatmap" => heatmap_view(&d, call),
            "comparison" => comparison_view(&d, call),
            other => panic!("no check for the view {other}"),
        }
    }
}

#[test]
fn dialog_texts_match() {
    let (d, _) = load();
    let catalog = &d.catalog;
    let stored: Vec<(String, String)> =
        [("colemak", "Colemak"), ("qwerty", "My QWERTY"), ("colemak", "Again"), ("dvorak", "Dvorak")]
            .map(|(id, name)| (id.to_owned(), name.to_owned()))
            .to_vec();
    let object = |pairs: &Value| -> Value {
        list(pairs).iter().map(|p| (text(&p[0]).to_owned(), p[1].clone())).collect::<Map<_, _>>().into()
    };
    replay(&["dialogs"], |call| {
        let a = |i| call.arg(i);
        Some(match call.function.as_str() {
            "finger-keys" => {
                let assigned = assignments(&call.raw_args).unwrap();
                let keys = finger_assignment_keys(catalog, Theme::Dark, d.snapshot.keys(), &assigned);
                let labels: Map<String, Value> =
                    keys.iter().map(|(pos, k)| (pos.clone(), k.label.clone().into())).collect();
                let colors: Map<String, Value> =
                    keys.iter().map(|(pos, k)| (pos.clone(), css(Color::Hsl(k.color)).into())).collect();
                check(&object(&call.result["labels"]), labels, "finger labels");
                check(&object(&call.result["colors"]), colors, "finger colors");
                call.result.clone()
            }
            "selector-options" => {
                json!(layout_comparison::layout_options(&stored, Some(text(a(0))), false))
            }
            "export-buttons" => {
                let source = text(a(0));
                let options = layout_comparison::layout_options(&stored, Some(source), true);
                let names: Vec<&str> = options.iter().map(|(_, name)| name.as_str()).collect();
                check(&call.result["options"], names, call.context());
                let apps = list(a(1)).iter().filter(|n| n.as_str() != Some("__unknown__")).count();
                for seen in list(&call.result["seen"]) {
                    let selected: Vec<String> = list(&seen["selected"])
                        .iter()
                        .map(|name| options.iter().find(|(_, n)| n == text(name)).unwrap().0.clone())
                        .collect();
                    let target = export::target_button_label(catalog, &selected, &options);
                    check(&seen["texts"][0], target, call.context());
                }
                for step in list(&call.result["apps"]) {
                    let label = export::app_button_label(catalog, &texts(&step["selected"]), apps);
                    check(&step["text"], label, call.context());
                }
                call.result.clone()
            }
            "goal-input" => json!(streak::parse_goal_input(text(a(0)), num(a(1)))),
            _ => return None,
        })
    });
}

#[test]
fn screen_texts_match() {
    let (d, _) = load();
    let catalog = &d.catalog;
    replay(&["page"], |call| {
        let a = |i| call.arg(i);
        Some(match call.function.as_str() {
            "skip-warning" => json!(layout_comparison::skip_warning(
                catalog,
                opt_num(a(0)),
                opt_num(a(1)),
                a(2).as_bool().unwrap(),
            )),
            "goal-save" => {
                let stored = (!a(0).is_null()).then(|| js(a(0)));
                let next = GoalPair { days: num(&a(1)["days"]), keystrokes: num(&a(1)["keystrokes"]) };
                let patch = GoalSettings::patch(stored.as_ref(), &call.zone, next, text(a(2)));
                json!(patch.map(|p| json!({"analyze": from_js(&p)})))
            }
            "comparison" => {
                let targets = layout_comparison::comparison_targets(&js(&json!({"targets": a(0)})));
                let name = |id: &str| (id == "colemak").then(|| "Colemak".to_owned());
                let mut columns = vec!["Metric".to_owned()];
                columns.extend(layout_comparison::column_labels(catalog, &targets, name));
                let (fewer, more) = layout_comparison::heatmap_diff_legend();
                // The legend's alpha has two decimals, as the recorded text does.
                let swatch = |c: Rgba| format!("rgba({}, {}, {}, {:.2})", c.r, c.g, c.b, c.a);
                check(&call.result["columns"], columns, call.context());
                check(&call.result["skip"], layout_comparison::max_skip_rate(&targets), call.context());
                check(&call.result["swatches"], [swatch(fewer), swatch(more)], call.context());
                call.result.clone()
            }
            _ => return None,
        })
    });
}

#[test]
fn matrix_counts_make_the_layer_heatmaps() {
    let (d, _) = load();
    for (layer, expected) in list(&d.raw["layerCells"]).iter().enumerate() {
        let rows: Vec<MatrixCounts> = matrix_rows(&d.raw["cells"])
            .into_iter()
            .filter(|c| c.layer == layer as f64)
            .map(|c| MatrixCounts { row: c.row, col: c.col, total: c.count, tap: c.tap, hold: c.hold })
            .collect();
        check(expected, ergonomics::heatmap_by_cell(&rows), layer);
    }
}
