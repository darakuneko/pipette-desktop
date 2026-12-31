// SPDX-License-Identifier: GPL-2.0-or-later
//! The number, date and duration formatters and the small calculations
//! against the recorded results of the TypeScript modules.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_stats::benchmarks::*;
use pipette_stats::format::*;
use pipette_stats::locale::{self, Locale};
use pipette_stats::{LocalZone, OBSERVATION_HOLE_MS, bucket, duration_buckets, js, kspc, wpm};
use serde_json::{Value, json};

#[test]
fn numbers_match() {
    for case in list(&fixture("numbers")) {
        let n = num(&case["n"]);
        check(&case["round"], js::round(n), n);
        let fixed: Vec<String> = (0..4).map(|d| js::to_fixed(n, d)).collect();
        check(&case["fixed"], fixed, n);
        check(&case["text"], js::number(n), n);
    }
}

#[test]
fn locales_match() {
    for case in list(&fixture("locales")) {
        let tag = text(&case["locale"]);
        let loc = Locale::from_tag(tag);
        for pair in list(&case["numbers"]) {
            let n = num(&pair[0]);
            check(&pair[1], locale::number(loc, n), format!("{tag} {n}"));
        }
        for pair in list(&case["dates"]) {
            check(&pair[1], locale::date(loc, &LocalZone::utc(), num(&pair[0])), tag);
        }
    }
}

#[test]
fn locale_tags() {
    assert_eq!(Locale::from_tag("ja_JP.UTF-8"), Locale::JaJp);
    assert_eq!(Locale::from_tag("C"), Locale::EnUs);
    // As WebKitGTK reads the POSIX form: digits are not grouped.
    assert_eq!(Locale::from_tag("C.UTF-8"), Locale::EnUsPosix);
    assert_eq!(locale::number(Locale::from_tag("C.utf8"), 1_234_567.5), "1234567.5");
    assert_eq!(Locale::from_tag(""), Locale::EnUs);
    assert_eq!(Locale::from_tag("de_CH"), Locale::EnUs);
    assert_eq!(Locale::from_tag("pt-BR"), Locale::PtBr);
}

#[test]
fn formatters_match() {
    let f = fixture("format");
    for pair in list(&f["activeDuration"]) {
        check(&pair[1], format_active_duration(num(&pair[0])), &pair[0]);
    }
    for pair in list(&f["duration"]) {
        check(&pair[1], format_duration(num(&pair[0])), &pair[0]);
    }
    for row in list(&f["share"]) {
        let v = num(&row[0]);
        check(&row[1], format_share_percent(v), v);
        check(&row[2], format_percent_label(Some(v)), v);
        check(&row[3], format_signed_percent(v), v);
        check(&row[4], fmt_ms(Some(v)), v);
        check(&row[5], wpm::format_wpm(v), v);
    }
    let samples = |value: &Value| -> Vec<WeightedSample> {
        list(value)
            .iter()
            .map(|s| WeightedSample { value: num(&s["value"]), weight: num(&s["weight"]) })
            .collect()
    };
    for pair in list(&f["weightedMedian"]) {
        check(&pair[1], weighted_median(&samples(&pair[0])), &pair[0]);
    }
    for pair in list(&f["median"]) {
        let values: Vec<f64> = list(&pair[0]).iter().map(num).collect();
        check(&pair[1], median(&values), &pair[0]);
    }
    check(&f["hourLabel"], (0..24).map(format_hour_label).collect::<Vec<_>>(), "hours");
    let bins = [Some(100.0), Some(200.0), None];
    let closed = [Some(100.0), Some(200.0)];
    for row in list(&f["bucketIndex"]) {
        let v = num(&row[0]);
        check(&row[1], find_bucket_index(&bins, |b| *b, v), v);
        check(&row[2], find_bucket_index(&closed, |b| *b, v), v);
    }
}

#[test]
fn wpm_matches() {
    for case in list(&fixture("wpm")) {
        let (keys, ms) = (num(&case["keystrokes"]), num(&case["activeMs"]));
        let value = wpm::compute_wpm(keys, ms);
        check(&case["wpm"], value, case);
        let qualified: Vec<bool> =
            [0.0, 60_000.0].iter().map(|&min| wpm::is_wpm_qualified(keys, ms, value, min)).collect();
        check(&case["qualified"], qualified, case);
    }
}

#[test]
fn shared_values_match() {
    let f = fixture("shared");
    check(&f["observationHoleMs"], OBSERVATION_HOLE_MS, "hole");
    check(&f["durationBounds"], duration_buckets::DURATION_BUCKET_UPPER_BOUNDS_MS, "bounds");
    check(&f["durationCenters"], duration_buckets::DURATION_BUCKET_CENTERS_MS, "centers");
    check(&f["durationTop"], duration_buckets::DURATION_BUCKET_SYNTHETIC_TOP_UPPER_MS, "top");
    let lower: Vec<f64> = (0..8).map(duration_buckets::duration_bucket_lower_bound_ms).collect();
    check(&f["durationLower"], lower, "lower");
    for row in list(&f["kspc"]) {
        let value = kspc::compute_kspc(num(&row[0]), num(&row[1]));
        check(&row[2], value, row);
        check(&row[3], value.map(kspc::format_kspc), row);
    }
    check(
        &f["stats"],
        json!({
            "BENCHMARK_WPM": BENCHMARK_WPM,
            "BENCHMARK_IKI_MS": BENCHMARK_IKI_MS,
            "BENCHMARK_KEYPRESS_DURATION_MS": BENCHMARK_KEYPRESS_DURATION_MS,
            "BENCHMARK_UNCORRECTED_ERROR_RATE_PCT": BENCHMARK_UNCORRECTED_ERROR_RATE_PCT,
            "BENCHMARK_ERROR_CORRECTION_RATE_PCT": BENCHMARK_ERROR_CORRECTION_RATE_PCT,
            "BENCHMARK_KSPC": BENCHMARK_KSPC,
            "BENCHMARK_LEFT_HAND_IKI_MS": BENCHMARK_LEFT_HAND_IKI_MS,
            "BENCHMARK_RIGHT_HAND_IKI_MS": BENCHMARK_RIGHT_HAND_IKI_MS,
            "BENCHMARK_ALTERNATION_IKI_MS": BENCHMARK_ALTERNATION_IKI_MS,
            "BENCHMARK_LETTER_REPETITION_IKI_MS": BENCHMARK_LETTER_REPETITION_IKI_MS,
            "BENCHMARK_ROLLOVER_RATIO_PCT": BENCHMARK_ROLLOVER_RATIO_PCT,
            "BENCHMARK_SUBSTITUTION_RATE_PCT": BENCHMARK_SUBSTITUTION_RATE_PCT,
            "BENCHMARK_OMISSION_RATE_PCT": BENCHMARK_OMISSION_RATE_PCT,
            "BENCHMARK_INSERTION_RATE_PCT": BENCHMARK_INSERTION_RATE_PCT,
            "BENCHMARK_FAST_TYPIST_WPM": BENCHMARK_FAST_TYPIST_WPM,
            "BENCHMARK_SLOW_TYPIST_WPM": BENCHMARK_SLOW_TYPIST_WPM,
        }),
        "stats",
    );
    check(&f["centroids"], TYPIST_CLUSTER_CENTROIDS, "centroids");
    for row in list(&f["positions"]) {
        let stat = BenchmarkStat { mean: num(&row[1]), sd: num(&row[2]) };
        check(&row[3], benchmark_position(num(&row[0]), stat), row);
    }
}

#[test]
fn zones_match() {
    for case in list(&fixture("zones")) {
        let name = text(&case["zone"]);
        let zone = LocalZone::named(name).unwrap();
        for row in list(&case["snaps"]) {
            let ms = num(&row[0]);
            for (width, expected) in bucket::GRANULARITIES
                .iter()
                .copied()
                .chain([420_000.0, 90_000.0, 172_800_000.0])
                .zip(list(&row[1]))
            {
                check(
                    expected,
                    bucket::snap_bucket_start_local(&zone, ms, width),
                    format!("{name} {ms} {width}"),
                );
            }
        }
        for row in list(&case["labels"]) {
            let ms = num(&row[0]);
            let iso = text(&row[1]);
            let context = format!("{name} {iso}");
            check(&row[2], format_bucket_axis_label(&zone, ms, 60_000.0), &context);
            check(&row[3], format_bucket_axis_label(&zone, ms, 86_400_000.0), &context);
            check(&row[4], format_date(&zone, iso), &context);
            check(&row[5], format_date_time_ms(&zone, ms), &context);
            check(&row[6], format_date_short_ms(&zone, ms), &context);
            check(&row[5], format_date_time(&zone, iso), &context);
            check(&row[6], format_date_short(&zone, iso), &context);
        }
        for row in list(&case["parses"]) {
            let value = text(&row[0]);
            let context = format!("{name} {value}");
            check(&row[1], zone.date_parse(value), &context);
            check(&row[2], format_date(&zone, value), &context);
        }
    }
}

#[test]
fn buckets_match() {
    let f = fixture("buckets");
    check(&f["granularities"], bucket::GRANULARITIES, "granularities");
    for row in list(&f["pick"]) {
        let (span, target) = (num(&row[0]), num(&row[1]));
        check(&row[2], bucket::pick_bucket_ms(1000.0, 1000.0 + span, target), row);
    }
}

#[test]
fn invalid_times_stay_invalid() {
    let zone = LocalZone::utc();
    assert!(zone.parts(f64::NAN).is_none());
    assert!(zone.time_ms(i64::MAX, 0, 1, 0, 0).is_nan());
    assert!(zone.day_start_ms(f64::INFINITY).is_nan());
    assert!(bucket::snap_bucket_start_local(&zone, f64::NAN, bucket::DAY_MS).is_nan());
    assert_eq!(format_date(&zone, "not a date"), "not a date");
}

#[test]
fn a_number_that_is_not_one_sorts_last() {
    let mut numbers = [f64::NAN, 2.0, -1.0, f64::NAN, f64::INFINITY, 0.0];
    numbers.sort_by(|a, b| js::compare(*a, *b));
    assert_eq!(numbers[..4], [-1.0, 0.0, 2.0, f64::INFINITY]);
    assert!(numbers[4..].iter().all(|n| n.is_nan()));
}
