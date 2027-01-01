// SPDX-License-Identifier: GPL-2.0-or-later
//! Stored values far outside what the app writes: nothing built from them may
//! take all the memory or run on. The earlier app has no such limits, so these
//! check bounds, not recorded results.

#![allow(clippy::unwrap_used)]

use std::time::Instant;

use pipette_analyze::bucket::{MAX_SERIES_POINTS, bucket_width_ms, chosen_bucket_ms, limit_bucket_ms};
use pipette_analyze::chart::{Axis, MAX_TICKS, fixed_domain_ticks, log_ticks, nice_ticks};
use pipette_analyze::filters::{
    DeviceScope, Granularity, MAX_DEVICE_SCOPES, PayloadError, normalize_app_scopes, normalize_device_scopes,
    parse_filter_snapshot,
};
use pipette_analyze::heatmap::build_layer_keycodes;
use pipette_analyze::layer::{aggregate_layer_activations, aggregate_layer_keystrokes, build_layer_bars};
use pipette_analyze::rollover::bucket_rollover_minutes;
use pipette_analyze::snapshot::{KeymapSnapshot, MAX_SNAPSHOT_LAYERS};
use pipette_analyze::{LocalZone, RangeMs};
use pipette_keycodes::KeycodeTable;
use pipette_typing_analytics_db::{LayerUsageRow, MatrixCellRow};

const MINUTE_MS: f64 = 60_000.0;
const DAY_MS: f64 = 86_400_000.0;
const NOW_MS: f64 = 1_798_675_200_000.0;

fn condition(range: &str) -> String {
    format!(r#"{{"version":1,"analysisTab":"wpm","range":{range},"filters":{{}}}}"#)
}

/// Every series built from `range` stays short and quick.
fn check_series(range: RangeMs, width: f64) {
    let zone = LocalZone::named("America/New_York").unwrap();
    let started = Instant::now();
    let buckets = bucket_rollover_minutes(&zone, &[], range, width);
    assert!(
        buckets.len() as f64 <= MAX_SERIES_POINTS + 2.0,
        "{} buckets for {range:?} at {width}",
        buckets.len()
    );
    assert!(started.elapsed().as_secs() < 20, "{range:?} at {width} took {:?}", started.elapsed());
}

#[test]
fn a_condition_outside_the_dates_is_refused() {
    for range in [
        r#"{"fromMs":0,"toMs":1e999}"#,
        r#"{"fromMs":-1e999,"toMs":0}"#,
        r#"{"fromMs":0,"toMs":8.64e15000}"#,
        r#"{"fromMs":0,"toMs":8640000000000001}"#,
        r#"{"fromMs":0}"#,
        r#"{"fromMs":"0","toMs":1}"#,
    ] {
        assert_eq!(parse_filter_snapshot(&condition(range)), Err(PayloadError::Unreadable), "{range}");
    }
    let furthest = condition(r#"{"fromMs":-8640000000000000,"toMs":8640000000000000}"#);
    assert!(parse_filter_snapshot(&furthest).is_ok());
}

#[test]
fn a_long_range_widens_the_buckets() {
    // Microseconds written where milliseconds belong, and the furthest dates.
    for to in [1_798_675_200_000_000.0, 8.64e15] {
        let range = RangeMs::new(0.0, to);
        check_series(range, bucket_width_ms(range, Granularity::Auto));
        check_series(range, MINUTE_MS);
    }
    check_series(RangeMs::new(-8.64e15, 8.64e15), 1.0);
    // Any positive integer passes the settings check.
    let week = RangeMs::new(NOW_MS - 7.0 * DAY_MS, NOW_MS);
    assert_eq!(chosen_bucket_ms(week, Granularity::Ms(1.0)), MINUTE_MS);
    check_series(week, 1.0);
    let epoch = RangeMs::new(0.0, NOW_MS);
    assert!(NOW_MS / bucket_width_ms(epoch, Granularity::Ms(MINUTE_MS)) <= MAX_SERIES_POINTS);
    check_series(epoch, MINUTE_MS);
    assert!(
        bucket_rollover_minutes(&LocalZone::utc(), &[], RangeMs::new(0.0, f64::INFINITY), MINUTE_MS)
            .is_empty()
    );
}

#[test]
fn buckets_widen_only_past_the_limit() {
    let span = |minutes: f64| RangeMs::new(0.0, minutes * MINUTE_MS);
    assert_eq!(limit_bucket_ms(span(5000.0), MINUTE_MS), MINUTE_MS);
    assert_eq!(limit_bucket_ms(span(5001.0), MINUTE_MS), 5.0 * MINUTE_MS);
    assert_eq!(limit_bucket_ms(span(1.0), f64::NAN), MINUTE_MS);
}

fn snapshot(layers: &str, rows: &str, cols: &str, qmk_id: &str) -> KeymapSnapshot {
    let text = format!(
        r#"{{"layers":{layers},"matrix":{{"rows":{rows},"cols":{cols}}},"keymap":[[["{qmk_id}","KC_B"]]],"layout":{{"keys":[]}}}}"#
    );
    KeymapSnapshot::from_value(&pipette_js_json::parse(&text).unwrap()).unwrap()
}

#[test]
fn a_snapshot_is_no_larger_than_its_keymap() {
    let huge = snapshot("1e12", "1e12", "1e12", "KC_A");
    assert_eq!((huge.layers, huge.rows, huge.cols), (MAX_SNAPSHOT_LAYERS, 1, 2));
    let keys = build_layer_keycodes(&KeycodeTable::new(6), &huge, 0);
    assert_eq!(keys.keycodes.len(), 2);
}

#[test]
fn layer_bars_stop_at_the_last_layer() {
    let far = snapshot("1e12", "1", "2", "MO(4000000000)");
    let cell = MatrixCellRow { layer: 0.0, row: 0.0, col: 0.0, count: 1.0, tap: 0.0, hold: 1.0 };
    let activations = aggregate_layer_activations(&[cell], &far, None);
    let usage = aggregate_layer_keystrokes(&[
        LayerUsageRow { layer: 1e12, keystrokes: 1.0 },
        LayerUsageRow { layer: 32.0, keystrokes: 1.0 },
        LayerUsageRow { layer: 2.0, keystrokes: 1.0 },
    ]);
    for (counts, layer_count, bars) in [(&activations, 0, 0), (&usage, 0, 3), (&usage, 1_000_000_000_000, 32)]
    {
        let found = build_layer_bars(counts, layer_count, &[], |l| l.to_string(), None);
        assert_eq!(found.len(), bars);
    }
}

#[test]
fn an_axis_has_no_more_than_a_hundred_ticks() {
    let odd = [0.0, 5e-324, 1e-300, 1.0, 1e300, f64::MAX];
    for min in odd {
        for max in odd {
            for decimals in [true, false] {
                assert!(nice_ticks(min, max, decimals).len() <= MAX_TICKS, "{min} {max}");
                assert!(fixed_domain_ticks(min, max, decimals).len() <= MAX_TICKS, "{min} {max}");
                assert!(fixed_domain_ticks(-max, max, decimals).len() <= MAX_TICKS, "{min} {max}");
            }
            assert!(log_ticks(min, max, 5.0).len() <= MAX_TICKS, "{min} {max}");
            assert!(log_ticks(min, max, 1e18).len() <= MAX_TICKS, "{min} {max}");
        }
        assert!(Axis::from_zero([min], true).unwrap().ticks.len() <= MAX_TICKS);
        assert!(Axis::from_zero([min, -min], true).unwrap().ticks.len() <= MAX_TICKS);
    }
}

#[test]
fn long_stored_lists_are_read_quickly() {
    let names: Vec<String> = (0..200_000).map(|i| format!("app {i}")).collect();
    let scopes: Vec<DeviceScope> = (0..200_000).map(|i| DeviceScope::Hash(i.to_string())).collect();
    let started = Instant::now();
    assert_eq!(normalize_app_scopes(&names).len(), names.len());
    assert_eq!(normalize_device_scopes(&scopes).len(), MAX_DEVICE_SCOPES);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}
