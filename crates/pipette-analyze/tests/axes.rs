// SPDX-License-Identifier: GPL-2.0-or-later
//! The axes of the trend charts against the ticks of the earlier app's charts,
//! recorded once, with each line shown and hidden.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_analyze::bucket::{bucket_minute_stats, bucket_width_ms};
use pipette_analyze::chart::Axis;
use pipette_analyze::error_proxy::build_bks_rate_buckets;
use pipette_analyze::filters::{Granularity, IntervalUnit, LearningPeriod};
use pipette_analyze::interval::{self, Quartile};
use pipette_analyze::{RangeMs, learning_curve, rollover, wpm};
use pipette_stats::format::format_bucket_axis_label;
use pipette_stats::js::number;
use serde_json::{Value, json};

struct Drawn {
    name: &'static str,
    axis: Axis,
    labels: Vec<String>,
}

fn drawn(name: &'static str, axis: Option<&Axis>, label: impl Fn(f64) -> String) -> Option<Drawn> {
    let axis = axis?.clone();
    let labels = axis.ticks.iter().map(|&t| label(t)).collect();
    Some(Drawn { name, axis, labels })
}

/// Each tick sits where the chart draws it: at its position along the axis
/// line, which runs from the left for an x axis and from the bottom for a y
/// axis. The position leads back to the tick.
fn check_positions(found: &Drawn, recorded: &Value, context: &str) {
    let line = list(&recorded["line"]);
    let (start, end) =
        if found.name == "xAxis" { (num(&line[0]), num(&line[1])) } else { (num(&line[1]), num(&line[0])) };
    for (&tick, at) in found.axis.ticks.iter().zip(list(&recorded["at"])) {
        let position = found.axis.position(tick);
        let drawn = (num(at) - start) / (end - start);
        assert!((position - drawn).abs() < 1e-9, "{context} {tick}: {position} != {drawn}");
        let back = found.axis.value_at(position);
        let spread = found.axis.max - found.axis.min;
        assert!((back - tick).abs() <= 1e-9 * spread.max(tick.abs()), "{context} {tick}: {back}");
    }
}

#[test]
fn axes_match_the_drawn_ticks() {
    let dataset = calls("axes-data").remove(0).result;
    let range = range(&dataset["range"]);
    let width = bucket_width_ms(range, Granularity::Auto);
    let bks = bks_rows(&dataset["bks"]);
    let rollovers = rollover_rows(&dataset["rollover"]);
    let seeded = calls("view-data").remove(0).result;
    let snapshot = snapshot(&seeded["snapshot"]).unwrap();
    let snapshot_keys = snapshot.keys();

    replay(&["axes"], |call| {
        let zone = &call.zone;
        let a = |i| call.arg(i);
        let rows = match a(0).as_str() {
            Some("slow") => minute_rows(&dataset["slow"]),
            Some("quick") => minute_rows(&dataset["quick"]),
            _ => minute_rows(&dataset["minutes"]),
        };
        let benchmark = a(1).as_bool().unwrap_or(false);
        let hidden = texts(a(2));
        let is_hidden = |name: &str| hidden.iter().any(|h| h == name);
        let x = Axis::fixed(range.from_ms, range.to_ms);
        let time = |ms| format_bucket_axis_label(zone, ms, width);
        let axes: Vec<Option<Drawn>> = match call.function.as_str() {
            "wpm" => {
                let errors = build_bks_rate_buckets(zone, &bks, &rows, range, width);
                let series = wpm::wpm_series(&bucket_minute_stats(zone, &rows, range, width), &errors);
                let left = wpm::wpm_axis(&series, !is_hidden("WPM"), benchmark);
                let right = wpm::bks_axis(&series).filter(|_| !is_hidden("Bksp %"));
                vec![
                    drawn("xAxis", Some(&x), time),
                    drawn("yAxis", left.as_ref(), number),
                    drawn("yAxis", right.as_ref(), |v| format!("{}%", number(v))),
                ]
            }
            "interval" => {
                let series = interval::interval_series(&bucket_minute_stats(zone, &rows, range, width));
                let shown: Vec<Quartile> = Quartile::ALL
                    .iter()
                    .copied()
                    .filter(|q| {
                        let name = match q {
                            Quartile::Min => "Min",
                            Quartile::P25 => "p25",
                            Quartile::P50 => "Median",
                            Quartile::P75 => "p75",
                            Quartile::Max => "Max",
                        };
                        !is_hidden(name)
                    })
                    .collect();
                let y = interval::interval_axis(&series, &shown, benchmark);
                let label = |v| interval::interval_tick_label(v, IntervalUnit::Sec);
                vec![drawn("xAxis", Some(&x), time), drawn("yAxis", y.as_ref(), label)]
            }
            "rollover" => {
                let y = rollover::rollover_axis(benchmark);
                assert!(!rollovers.is_empty());
                vec![drawn("xAxis", Some(&x), time), drawn("yAxis", Some(&y), |v| format!("{}%", number(v)))]
            }
            "learning" => {
                let period = LearningPeriod::from_name(text(a(0))).unwrap();
                let now = num(&dataset["now"]);
                let by_pos = pipette_layout::ergonomics::build_ergonomics_by_pos(snapshot_keys)
                    .into_iter()
                    .map(|(pos, meta)| {
                        (pipette_layout::pos_key(f64::from(pos.row), f64::from(pos.col)), meta)
                    })
                    .collect();
                let buckets = learning_curve::build_learning_curve(
                    zone,
                    &by_day_rows(&dataset["byDay"]),
                    RangeMs::new(now - 80.0 * 86_400_000.0, now),
                    period,
                    &by_pos,
                    1000.0,
                );
                let (x, y) = learning_curve::learning_axes(&buckets).unwrap();
                let month = |ms| learning_curve::learning_axis_label(zone, ms, period);
                vec![drawn("xAxis", Some(&x), month), drawn("yAxis", Some(&y), learning_curve::format_score)]
            }
            "interval-title" => {
                return Some(json!([interval::interval_axis_title(IntervalUnit::Sec)]));
            }
            _ => return None,
        };
        let axes: Vec<Drawn> = axes.into_iter().flatten().collect();
        for (found, recorded) in axes.iter().zip(list(&call.result)) {
            check_positions(found, recorded, &call.context());
        }
        let recorded = list(&call.result);
        Some(if axes.len() == recorded.len() {
            axes.iter()
                .zip(recorded)
                .map(|(found, recorded)| {
                    let mut out = recorded.clone();
                    out["axis"] = found.name.into();
                    out["labels"] = json!(found.labels);
                    out
                })
                .collect()
        } else {
            json!(axes.iter().map(|a| &a.labels).collect::<Vec<_>>())
        })
    });
}
