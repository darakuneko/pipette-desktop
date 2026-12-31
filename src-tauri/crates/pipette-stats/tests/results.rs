// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved result figures against the recorded results of the TypeScript
//! modules.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_stats::results::*;
use serde_json::Value;

fn result(value: &Value) -> TypingTestResult {
    TypingTestResult::from_value(&pipette_js_json::parse(&value.to_string()).unwrap()).unwrap()
}

#[test]
fn derived_figures_match() {
    let f = fixture("results");
    for case in list(&f["results"]) {
        let value = &case["value"];
        let r = result(value);
        check(&case["label"], typing_test_result_material_label(&r), value);
        check(&case["kpm"], result_kpm(&r), value);
        check(&case["kspc"], result_kspc(&r), value);
        check(&case["hold"], result_avg_hold_ms(&r), value);
        check(&case["group"], error_class_group(&r), value);
    }
    for case in list(&f["sums"]) {
        let results: Vec<TypingTestResult> = list(&case["results"]).iter().map(result).collect();
        check(&case["total"], sum_error_class_groups(&results), &case["results"]);
    }
    for row in list(&f["materials"]) {
        check(&row[3], material_label(text(&row[0]), text(&row[1]), row[2].as_str()), row);
    }
}

#[test]
fn a_result_needs_a_date_a_wpm_and_an_accuracy() {
    for json in ["null", "[]", "{}", r#"{"date":"x","wpm":1}"#, r#"{"date":1,"wpm":1,"accuracy":1}"#] {
        assert_eq!(TypingTestResult::from_value(&pipette_js_json::parse(json).unwrap()), None, "{json}");
    }
}
