// SPDX-License-Identifier: GPL-2.0-or-later
//! The History table against what the TypeScript component renders and
//! exports (scripts/port-goldens/pipette-typing-test-history.ts).

mod common;

use common::*;
use pipette_stats::LocalZone;
use pipette_typing_test::heatmap::{HeatmapCell, HeatmapCells, HeatmapWindow};
use pipette_typing_test::history::*;
use pipette_typing_test::results::TypingTestResult;

fn translate(key: &str) -> String {
    key.to_owned()
}

#[test]
fn the_table_shows_and_exports_the_same_rows() {
    let data = fixture(include_bytes!("fixtures/runs.json.gz"));
    let zone = LocalZone::named(text(get(&data, "tz"))).expect("zone");
    let history = get(&data, "history");
    let results: Vec<TypingTestResult> =
        array(get(history, "results")).iter().filter_map(TypingTestResult::from_value).collect();
    let sources: TextSources = get(history, "sources")
        .as_object()
        .expect("sources")
        .iter()
        .map(|(id, p)| (id.to_string_lossy().into_owned(), text(p).to_owned()))
        .collect();
    let now = number(get(history, "now"));
    let views = array(get(history, "views"));
    assert!(views.len() > 60);
    for view in views {
        let label = |k| text(get(view, k));
        let context = format!(
            "{} {} {} {} {} {}",
            label("tab"),
            label("mode"),
            label("text"),
            label("period"),
            label("column"),
            label("direction")
        );
        let period = PeriodFilter::parse(label("period")).expect("period");
        let tab = HistoryTab::parse(label("tab")).expect("tab");
        let mode = ModeFilter::parse(label("mode")).expect("mode");
        let in_period = filter_results_by_period(&results, period, now, &zone);
        let texts = file_import_texts(&in_period, tab, &sources);
        let (rows, used_text) = filter_tab_results(&in_period, tab, mode, label("text"), &sources);
        let sorted = sort_results(
            &rows,
            SortColumn::parse(label("column")).expect("column"),
            SortDirection::parse(label("direction")).expect("direction"),
        );
        let shown: Vec<&str> = sorted.iter().map(TypingTestResult::date).collect();
        let want: Vec<&str> = array(get(view, "rows")).iter().map(text).collect();
        assert_eq!(shown, want, "{context}");
        let choices: Vec<(&str, &str)> = array(get(view, "texts"))
            .iter()
            .map(|c| (text(get(c, "value")), text(get(c, "label"))))
            .collect();
        let listed: Vec<(&str, &str)> = texts.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect();
        // The select is only there with texts.
        assert_eq!(listed, choices, "{context}");
        if let Some(csv) = get(view, "csv").as_str() {
            assert_eq!(build_results_csv(&rows), csv, "{context}");
            assert_eq!(export_filter_slug(tab, mode, &used_text, &texts), label("slug"), "{context}");
        }
    }
    for entry in array(get(history, "conditions")) {
        let tab = HistoryTab::parse(text(get(entry, "tab"))).expect("tab");
        let month = filter_results_by_period(&results, PeriodFilter::All, now, &zone);
        let (rows, _) = filter_tab_results(&month, tab, ModeFilter::All, "all", &sources);
        let got: Vec<(String, String)> =
            derive_distinct_conditions(&rows, &translate).into_iter().map(|c| (c.key, c.label)).collect();
        let want: Vec<(String, String)> = array(get(entry, "options"))
            .iter()
            .map(|o| (text(get(o, "value")).to_owned(), text(get(o, "label")).to_owned()))
            .collect();
        assert_eq!(got, want, "{}", text(get(entry, "tab")));
    }
}

#[test]
fn the_heatmap_fades_the_same_way() {
    let data = fixture(include_bytes!("fixtures/runs.json.gz"));
    let heatmap = get(&data, "heatmap");
    let mut window = HeatmapWindow::new(number(get(heatmap, "windowMs")));
    let reads = array(get(heatmap, "reads"));
    let results = array(get(heatmap, "results"));
    assert_eq!(reads.len(), results.len());
    for (i, (read, want)) in reads.iter().zip(results).enumerate() {
        let heat: HeatmapCells = get(read, "heat")
            .as_object()
            .expect("heat")
            .iter()
            .map(|(key, cell)| {
                let n = |k| number(get(cell, k));
                let cell = HeatmapCell { total: n("total"), tap: n("tap"), hold: n("hold") };
                (key.to_string_lossy().into_owned(), cell)
            })
            .collect();
        let now = number(get(read, "now"));
        let cells = if i == 0 { window.start(&heat, now) } else { window.poll(&heat, now) };
        let got: Vec<(&str, [f64; 3])> =
            cells.iter().map(|(k, c)| (k.as_str(), [c.total, c.tap, c.hold])).collect();
        let want_cells: Vec<(&str, [f64; 3])> = array(get(want, "cells"))
            .iter()
            .map(|entry| {
                let cell = &array(entry)[1];
                let n = |k| number(get(cell, k));
                (text(&array(entry)[0]), [n("total"), n("tap"), n("hold")])
            })
            .collect();
        assert_eq!(got, want_cells, "read {i}");
        let peak = window.peak();
        let want_peak =
            [number(get(want, "maxTotal")), number(get(want, "maxTap")), number(get(want, "maxHold"))];
        assert_eq!([peak.total, peak.tap, peak.hold], want_peak, "read {i}");
    }
}
