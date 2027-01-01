// SPDX-License-Identifier: GPL-2.0-or-later
//! The values that sit exactly on a threshold, against results recorded once
//! from the earlier app; and the learning curve's first day, where the crate
//! differs from it on purpose.

#![allow(clippy::unwrap_used)]

mod common;

use common::view::pairs;
use common::*;
use pipette_analyze::bigram::KeycodeFingers;
use pipette_analyze::by_app;
use pipette_analyze::color::Theme;
use pipette_analyze::ergonomics;
use pipette_analyze::filters::{HeatmapNormalization, LearningPeriod, default_range};
use pipette_analyze::heatmap;
use pipette_analyze::learning_curve;
use pipette_analyze::profile::{self, ProfileInput};
use pipette_analyze::tapping_term;
use pipette_analyze::weekly;
use pipette_stats::locale::Locale;
use pipette_stats::results::TypingTestResult;
use serde_json::{Value, json};

#[test]
fn values_on_a_threshold_match() {
    let catalog = catalog();
    replay(&["edges"], |call| {
        let zone = &call.zone;
        let a = |i| call.arg(i);
        Some(match call.function.as_str() {
            "weekly" => json!(weekly::compute_weekly_report(zone, &daily_rows(a(0)), text(a(1)))),
            "fatigue" => json!(profile::classify_fatigue(zone, &minute_rows(a(0)), range(a(1)))),
            "sfb" => json!(profile::classify_sfb_from_pairs(&pairs(a(0)))),
            "tapping-term" => {
                let hist: Vec<f64> = list(a(0)).iter().map(num).collect();
                json!(tapping_term::analyze_tapping_term(&hist, num(a(1))))
            }
            "per-hour" => json!(heatmap::sum_and_normalize_group_cells(
                &[0],
                &layer_cells(a(0)),
                range(a(1)),
                HeatmapNormalization::PerHour,
            )),
            "default-range" => json!(default_range(num(a(0)))),
            "app-usage" => {
                let rows = named_totals(a(0));
                let slices = by_app::app_usage_slices(&catalog, Locale::EnUs, Theme::Dark, &rows);
                slices.iter().map(|s| json!([s.name, s.value])).collect()
            }
            "profile-window" => {
                let results: Vec<TypingTestResult> =
                    list(a(0)).iter().filter_map(|r| TypingTestResult::from_value(&js(r))).collect();
                let fingers = KeycodeFingers::new();
                let input = ProfileInput {
                    daily: &[],
                    today: text(a(1)),
                    bigrams: &[],
                    minute_stats: &[],
                    fingers: &fingers,
                    snapshot: None,
                    results: &results,
                    typing_test_scopes: &[],
                    run_id_scopes: &[],
                };
                let found = profile::typing_profile(zone, &call.table, &input);
                let items = profile::typing_profile_items(&catalog, &found);
                let kspc = items.iter().find(|i| i.label_key == "analyze.summary.profile.kspcLabel").unwrap();
                Value::from(kspc.value.clone())
            }
            "learning" => {
                // Replayed by the test below.
                return Some(untagged(&call.result));
            }
            _ => return None,
        })
    });
}

/// The earlier app leaves out the day a range starts in unless it starts at
/// midnight, although that day's rows hold only keystrokes of the range. Here
/// the day counts: a range that starts at nine gives what the earlier app
/// gives for the same rows from midnight.
#[test]
fn the_learning_curve_counts_the_day_a_range_starts_in() {
    let keys = seeded_layout();
    let by_pos = ergonomics::ergonomics_by_pos(&keys.keys);
    let recorded: Vec<Call> = calls("edges").into_iter().filter(|c| c.function == "learning").collect();
    assert!(!recorded.is_empty());
    for call in recorded {
        let mut late = range(call.arg(1));
        late.from_ms += 9.0 * 3_600_000.0;
        let buckets = learning_curve::build_learning_curve(
            &call.zone,
            &by_day_rows(call.arg(0)),
            late,
            LearningPeriod::Week,
            &by_pos,
            ergonomics::DEFAULT_LEARNING_MIN_SAMPLE,
        );
        check(&call.result["buckets"], buckets, call.context());
    }
}

/// The layout the recording used.
fn seeded_layout() -> pipette_analyze::snapshot::SnapshotLayout {
    let dataset = calls("view-data").remove(0).result;
    snapshot(&dataset["snapshot"]).unwrap().layout.unwrap()
}
