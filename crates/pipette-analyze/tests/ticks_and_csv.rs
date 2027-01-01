// SPDX-License-Identifier: GPL-2.0-or-later
//! The axis ticks against those of the earlier app's chart library, and the
//! export's CSV files against those of its builders, recorded once.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_analyze::chart;
use pipette_analyze::csv::{self, HeatmapCsvInput, LayerCsvInput, WpmCsvInput};
use pipette_analyze::filters::{
    ActivityMetric, AggregateMode, AnalyzeFilters, FingerAssignments, Granularity, HeatmapNormalization,
    IntervalViewMode, WpmViewMode,
};
use pipette_analyze::layout_comparison::comparison_targets;
use pipette_analyze::snapshot::KeymapSnapshot;
use pipette_layout::ergonomics::FingerType;
use serde_json::json;

#[test]
fn ticks_match_the_chart_library() {
    replay(&["ticks"], |call| {
        let a = |i| call.arg(i);
        let decimals = || a(2).as_bool().unwrap();
        Some(match call.function.as_str() {
            "nice" => json!(chart::nice_ticks(num(a(0)), num(a(1)), decimals())),
            "fixed" => json!(chart::fixed_domain_ticks(num(a(0)), num(a(1)), decimals())),
            "log" => json!(chart::log_ticks(num(a(0)), num(a(1)), 5.0)),
            _ => return None,
        })
    });
}

/// The snapshot the recordings were seeded with, as the export holds it: the
/// keys of the recorded dataset's layout.
fn seeded_snapshot(protocol: Option<i32>) -> KeymapSnapshot {
    let dataset = &calls("view-data")[0];
    let mut snap = snapshot(&dataset.result["snapshot"]).unwrap();
    snap.vial_protocol = protocol;
    snap
}

#[test]
fn csv_files_match() {
    let catalog = catalog();
    let call = &calls("view-csv")[0];
    let input = call.arg_object();
    let expected = &call.result;
    let zone = &call.zone;
    let table = &call.table;

    let range = range(&input["range"]);
    let minutes = minute_rows(&input["minutes"]);
    let bks = bks_rows(&input["bks"]);
    let daily = daily_rows(&input["daily"]);
    let sessions = session_rows(&input["sessions"]);
    let duration = duration_totals(&input["duration"]);
    let cells = matrix_rows(&input["cells"]);
    let layer_names = texts(&input["layerNames"]);
    let layer_cells: indexmap::IndexMap<u32, _> =
        list(&input["layerCells"]).iter().enumerate().map(|(i, c)| (i as u32, heat_cells(c))).collect();
    let snap = seeded_snapshot(Some(6));
    let overrides: FingerAssignments =
        [("1,3", FingerType::RightThumb), ("2,4", FingerType::LeftPinky), ("0,0", FingerType::LeftIndex)]
            .into_iter()
            .map(|(k, f)| (k.to_owned(), f))
            .collect();

    let file = |name: &str, entry: csv::CsvBundleEntry| check(&expected[name], entry, name);

    file("summary", csv::build_summary_csv(zone, &daily, range));
    for (name, view_mode) in
        [("wpm-timeSeries", WpmViewMode::TimeSeries), ("wpm-timeOfDay", WpmViewMode::TimeOfDay)]
    {
        let wpm = WpmCsvInput {
            rows: &minutes,
            bks_rows: &bks,
            range,
            granularity: Granularity::Auto,
            view_mode,
            min_active_ms: 60_000.0,
        };
        file(name, csv::build_wpm_csv(zone, &wpm));
    }
    for (name, view_mode) in [
        ("interval-timeSeries", IntervalViewMode::TimeSeries),
        ("interval-distribution", IntervalViewMode::Distribution),
    ] {
        let day = Granularity::Ms(86_400_000.0);
        file(name, csv::build_interval_csv(zone, &minutes, range, day, view_mode));
    }
    file("duration", csv::build_duration_distribution_csv(&duration));
    for (name, metric) in [
        ("activity-keystrokes", ActivityMetric::Keystrokes),
        ("activity-wpm", ActivityMetric::Wpm),
        ("activity-sessions", ActivityMetric::Sessions),
    ] {
        file(name, csv::build_activity_csv(zone, &minutes, &sessions, range, metric, 60_000.0));
    }
    file("byApp", csv::build_by_app_csv(&named_totals(&input["usage"]), &named_totals(&input["wpm"])));

    let usage = layer_usage_rows(&input["layerUsage"]);
    for (name, snapshot) in [("layer", Some(&snap)), ("layerNoSnapshot", None)] {
        let layer = LayerCsvInput {
            usage: &usage,
            cells: &cells,
            snapshot,
            layer_names: &layer_names,
            base_layer: 0,
        };
        file(name, csv::build_layer_csv(&catalog, &layer));
    }
    file("ergonomics", csv::build_ergonomics_csv(&catalog, &layer_cells, &snap, &overrides));

    let bigrams = bigram_entries(&input["bigrams"]);
    let trigrams = bigram_entries(&input["trigrams"]);
    let unnumbered = seeded_snapshot(None);
    for (name, entries, gram, snapshot) in [
        ("bigrams", &bigrams, 2, Some(&snap)),
        ("bigramsNoSnapshot", &bigrams, 2, None),
        ("bigramsNoProtocol", &bigrams, 2, Some(&unnumbered)),
        ("trigrams", &trigrams, 3, Some(&snap)),
    ] {
        file(name, csv::build_bigrams_csv(table, entries, gram, snapshot, &overrides));
    }

    let targets = comparison_targets(&js(&input["comparison"]));
    let name_of = |id: &str| Some(if id == "qwerty" { "QWERTY".to_owned() } else { format!("Label {id}") });
    file("comparison", csv::build_layout_comparison_csv(&catalog, &targets, name_of));

    let mut heatmap = AnalyzeFilters::defaults("2026-03").heatmap;
    heatmap.selected_layers = vec![0, 1, 2];
    heatmap.groups = vec![vec![0], vec![1, 2]];
    for (name, aggregate_mode, normalization) in [
        ("heatmap", heatmap.aggregate_mode, heatmap.normalization),
        ("heatmapChar", AggregateMode::Char, HeatmapNormalization::ShareOfTotal),
    ] {
        heatmap.aggregate_mode = aggregate_mode;
        heatmap.normalization = normalization;
        let input = HeatmapCsvInput {
            layer_cells: &layer_cells,
            duration_cells: &duration,
            snapshot: &snap,
            filters: &heatmap,
            range,
        };
        file(name, csv::build_heatmap_csv(&catalog, table, &input));
    }
}
