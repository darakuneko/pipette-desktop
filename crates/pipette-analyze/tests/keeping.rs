// SPDX-License-Identifier: GPL-2.0-or-later
//! What is stored and this version does not read survives its writes. The
//! earlier app drops some of it, so these check the rule rather than recorded
//! results.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_analyze::filters::{
    AnalysisTab, AnalyzeFilters, HeatmapNormalization, WpmViewMode, apply_filter_snapshot,
    filter_snapshot_json, parse_filter_snapshot,
};
use pipette_analyze::streak::{GoalPair, GoalSettings};
use pipette_analyze::{LocalZone, RangeMs};
use serde_json::{Value, json};

const MONTH: &str = "2026-03";

fn stored_filters() -> Value {
    json!({
        "future": {"a": [1, 2]},
        "deviceScopes": ["own", "own"],
        "appScopes": [" Code "],
        "heatmap": {"normalization": "zScore", "selectedLayers": [1], "palette": "warm"},
        "wpm": {"smoothing": 3, "viewMode": "timeSeries"},
        "activity": {"calendar": {"theme": "dark", "monthsToShow": 3}},
        "layer": "compact",
    })
}

fn written(filters: &AnalyzeFilters, stored: &Value) -> Value {
    from_js(&filters.write_back(Some(&js(stored)), MONTH).unwrap())
}

#[test]
fn unchanged_filters_leave_the_stored_object() {
    let stored = stored_filters();
    let restored = AnalyzeFilters::restore(Some(&js(&stored)), MONTH);
    assert_eq!(written(&restored, &stored), stored);
    assert_eq!(AnalyzeFilters::defaults(MONTH).write_back(None, MONTH), None);
}

#[test]
fn only_changed_filters_are_written() {
    let stored = stored_filters();
    let mut filters = AnalyzeFilters::restore(Some(&js(&stored)), MONTH);
    filters.wpm.view_mode = WpmViewMode::TimeOfDay;
    filters.activity.calendar.months_to_show = 12;
    let mut expected = stored.clone();
    expected["wpm"]["viewMode"] = "timeOfDay".into();
    expected["activity"]["calendar"]["monthsToShow"] = 12.into();
    assert_eq!(written(&filters, &stored), expected);

    // An unknown value goes when its field changes, and only then.
    filters.heatmap.normalization = HeatmapNormalization::PerHour;
    filters.layer.base_layer = 2;
    expected["heatmap"]["normalization"] = "perHour".into();
    expected["layer"] = json!({"baseLayer": 2});
    let second = written(&filters, &stored);
    assert_eq!(second, expected);
    // Back to the default over what was just written.
    filters.heatmap.normalization = HeatmapNormalization::Absolute;
    expected["heatmap"]["normalization"] = "absolute".into();
    assert_eq!(written(&filters, &second), expected);
}

#[test]
fn a_write_reads_back_as_the_filters_it_wrote() {
    let saved: Vec<Value> =
        calls("state").iter().filter(|c| c.function == "restore").map(|c| c.arg(0).clone()).collect();
    assert!(saved.len() > 5);
    let all: Vec<Value> = saved.into_iter().chain([stored_filters()]).collect();
    let read = |v: &Value| AnalyzeFilters::restore((!v.is_null()).then(|| js(v)).as_ref(), MONTH);
    for stored in &all {
        for target in &all {
            let filters = read(target);
            let stored_value = (!stored.is_null()).then(|| js(stored));
            let out = filters.write_back(stored_value.as_ref(), MONTH);
            assert_eq!(AnalyzeFilters::restore(out.as_ref(), MONTH), filters, "{target} over {stored}");
        }
    }
}

#[test]
fn an_overwritten_condition_keeps_what_it_does_not_read() {
    let previous = json!({
        "version": 1,
        "note": "mine",
        "analysisTab": "layer",
        "range": {"fromMs": 1, "toMs": 2, "zone": "Asia/Tokyo"},
        "filters": stored_filters(),
    })
    .to_string();
    let payload = parse_filter_snapshot(&previous).unwrap();
    let mut filters = apply_filter_snapshot(&AnalyzeFilters::defaults(MONTH), &payload);
    filters.wpm.view_mode = WpmViewMode::TimeOfDay;
    let text =
        filter_snapshot_json(AnalysisTab::Wpm, RangeMs::new(5.0, 6.0), &filters, Some(&previous), MONTH);
    let found: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(found["note"], "mine");
    assert_eq!(found["analysisTab"], "wpm");
    assert_eq!(found["range"], json!({"fromMs": 5, "toMs": 6, "zone": "Asia/Tokyo"}));
    let mut expected = stored_filters();
    expected["wpm"]["viewMode"] = "timeOfDay".into();
    assert_eq!(found["filters"], expected);

    // A condition of another version is replaced whole.
    let other = r#"{"version":2,"note":"mine","filters":{}}"#;
    let text = filter_snapshot_json(AnalysisTab::Wpm, RangeMs::new(5.0, 6.0), &filters, Some(other), MONTH);
    assert!(!text.contains("mine"));
}

#[test]
fn a_changed_goal_keeps_the_stored_history() {
    let stored = json!({
        "goalDays": "seven",
        "goalKeystrokes": 300,
        "goalHistory": [
            {"days": 5, "keystrokes": 500, "effectiveFrom": "2026-03-01T00:00:00.000Z", "note": "trip"},
            {"kind": "pause"},
        ],
    });
    let next = GoalPair { days: 10.0, keystrokes: 400.0 };
    let patch = GoalSettings::patch(Some(&js(&stored)), &LocalZone::utc(), next, "2026-03-15T03:00:00.000Z");
    let patch = from_js(&patch.unwrap());
    // The default read from the unknown value did not change.
    assert_eq!(patch["goalDays"], "seven");
    assert_eq!(patch["goalKeystrokes"], 400);
    let history = list(&patch["goalHistory"]);
    assert_eq!(history[..2], list(&stored["goalHistory"])[..]);
    assert_eq!(
        history[2],
        json!({"days": 10, "keystrokes": 300, "effectiveFrom": "2026-03-15T03:00:00.000Z"})
    );
}
