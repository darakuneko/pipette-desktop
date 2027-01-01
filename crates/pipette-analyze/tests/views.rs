// SPDX-License-Identifier: GPL-2.0-or-later
//! What the time based views draw from the seeded dataset: the stat cards,
//! chart series and tooltips, tables, titles and colours, as recorded once
//! from the earlier app.

#![allow(clippy::unwrap_used)]

mod common;

use common::view::*;
use common::*;
use pipette_analyze::activity;
use pipette_analyze::bigram::KeycodeFingers;
use pipette_analyze::bigram::{self};
use pipette_analyze::bucket::{bucket_minute_stats, bucket_width_ms};
use pipette_analyze::by_app;
use pipette_analyze::calendar::{self, CalendarInput};
use pipette_analyze::color::Theme;
use pipette_analyze::error_proxy::build_bks_rate_buckets;
use pipette_analyze::filters::{ActivityMetric, CalendarNormalization, IntervalUnit};
use pipette_analyze::interval::{self, Quartile};
use pipette_analyze::profile::{self, ProfileInput};
use pipette_analyze::rollover;
use pipette_analyze::sessions;
use pipette_analyze::streak::{self, GoalSettings};
use pipette_analyze::weekly;
use pipette_analyze::wpm;
use pipette_stats::format::format_bucket_axis_label;
use pipette_stats::results::TypingTestResult;
use serde_json::{Value, json};

fn wpm_view(d: &Data, call: &Call) {
    let (catalog, zone, range) = (&d.catalog, &d.zone, d.range);
    let rows = minute_rows(&d.raw["minutes"]);
    let min_active = num(&call.arg_object()["minActiveMs"]);
    if call.arg_object()["viewMode"] == "timeOfDay" {
        let hours = wpm::build_hour_of_day_wpm(zone, &rows, range, min_active);
        check_items(call, &wpm::hour_of_day_items(LOCALE, &hours.summary));
        let bars = wpm::hour_of_day_bars(catalog, LOCALE, &hours.bins);
        check_rows(call, 0, &["hour", "label", "wpm"], json!(bars));
        check_tooltips(call, 0, bars.iter().map(|b| tooltip(&b.tooltip)));
        check_fills(call, 0, bars.iter().map(|b| b.color));
        return;
    }
    let width = bucket_width_ms(range, granularity(&call.arg_object()["granularity"]));
    let bks = build_bks_rate_buckets(zone, &bks_rows(&d.raw["bks"]), &rows, range, width);
    let summary = wpm::wpm_summary(zone, &rows, range, width, min_active);
    let peaks = peak_records(&d.raw["peaks"]);
    let items = wpm::wpm_time_series_items(zone, LOCALE, &summary, Some(&bks.summary), peaks.as_ref());
    check_items(call, &items);
    let series = wpm::wpm_series(&bucket_minute_stats(zone, &rows, range, width), &bks);
    check_rows(call, 0, &["bucketStartMs", "wpm", "bksPercent"], json!(series));
    let header = |ms| format_bucket_axis_label(zone, ms, width);
    check_tooltips(
        call,
        0,
        series.iter().map(|p| tooltip(&wpm::wpm_point_tooltip(catalog, header(p.bucket_start_ms), p))),
    );
    check_ticks(call, 0, 0, header);
    let reference = wpm::wpm_reference_line(catalog);
    check(
        &chart(call, 0)["referenceLines"],
        vec![json!({"y": reference.y, "label": reference.label})],
        call.context(),
    );
}

fn interval_view(d: &Data, call: &Call) {
    let (catalog, zone, range) = (&d.catalog, &d.zone, d.range);
    let rows = minute_rows(&d.raw["minutes"]);
    let peaks = peak_records(&d.raw["peaks"]);
    let unit = IntervalUnit::from_name(text(&call.arg_object()["unit"])).unwrap();
    if call.arg_object()["viewMode"] == "distribution" {
        let histogram = interval::build_interval_histogram(&rows, range);
        let items = interval::interval_distribution_items(zone, &histogram.summary, unit, peaks.as_ref());
        check_items(call, &items);
        let bars = interval::interval_bars(catalog, LOCALE, &histogram);
        check_rows(call, 0, &["id", "label", "weight"], json!(bars));
        check_tooltips(call, 0, bars.iter().map(|b| tooltip(&b.tooltip)));
        check_fills(call, 0, bars.iter().map(|b| b.color));
        return;
    }
    let width = bucket_width_ms(range, granularity(&call.arg_object()["granularity"]));
    let summary = interval::build_interval_time_series_summary(&rows, range);
    check_items(call, &interval::interval_time_series_items(zone, &summary, unit, peaks.as_ref()));
    let series = interval::interval_series(&bucket_minute_stats(zone, &rows, range, width));
    check_rows(call, 0, &["bucketStartMs", "min", "p25", "p50", "p75", "max"], json!(series));
    let header = |ms| format_bucket_axis_label(zone, ms, width);
    check_tooltips(
        call,
        0,
        series.iter().map(|p| {
            let tip =
                interval::interval_point_tooltip(catalog, header(p.bucket_start_ms), p, &Quartile::ALL, unit);
            // The default layout writes a line's value without its name.
            tip.header
                .iter()
                .cloned()
                .chain(tip.rows.into_iter().map(|r| r.value))
                .collect::<Vec<_>>()
                .join("\n")
        }),
    );
    check_ticks(call, 0, 1, |ms| interval::interval_tick_label(ms, unit));
    let reference = interval::interval_reference_line(catalog);
    check(
        &chart(call, 0)["referenceLines"],
        vec![json!({"y": reference.y, "label": reference.label})],
        call.context(),
    );
}

fn activity_grid_view(d: &Data, call: &Call) {
    let catalog = &d.catalog;
    let metric = ActivityMetric::from_name(text(&call.arg_object()["metric"])).unwrap();
    let grid = activity::build_activity_grid(&d.zone, &minute_rows(&d.raw["minutes"]), d.range, 60_000.0);
    let items = if metric == ActivityMetric::Wpm {
        activity::wpm_cell_items(catalog, &grid.wpm_summary)
    } else {
        activity::keystrokes_items(catalog, LOCALE, &grid.keystrokes_summary)
    };
    check_items(call, &items);
    let peak = activity::activity_peak(&grid, metric);
    let total = grid.keystrokes_summary.total_keystrokes;
    let titles: Vec<String> =
        grid.cells.iter().map(|c| activity::cell_title(catalog, LOCALE, c, metric, total)).collect();
    check(&call.result["extra"]["titles"], titles, call.context());
    let paints: Vec<[String; 3]> = grid
        .cells
        .iter()
        .map(|c| {
            let paint = activity::cell_appearance(c, metric, peak);
            let number = pipette_stats::js::number;
            let filter = if paint.saturation < 1.0 {
                format!("saturate({})", number(paint.saturation))
            } else {
                String::new()
            };
            [css(paint.color), number(paint.opacity), filter]
        })
        .collect();
    check(&call.result["extra"]["cells"], paints, call.context());
    let legend = format!("0{}", activity::activity_legend_high(catalog, LOCALE, metric, peak));
    check(&call.result["extra"]["legend"], legend, call.context());
}

fn sessions_view(d: &Data, call: &Call) {
    let histogram = sessions::build_session_histogram(&session_rows(&d.raw["sessions"]));
    check_items(call, &sessions::session_items(LOCALE, &histogram.summary));
    let bars = sessions::session_bars(&d.catalog, LOCALE, &histogram);
    check_rows(call, 0, &["id", "label", "count"], json!(bars));
    check_tooltips(call, 0, bars.iter().map(|b| tooltip(&b.tooltip)));
}

fn calendar_view(d: &Data, call: &Call) {
    let (catalog, zone) = (&d.catalog, &d.zone);
    let params = call.arg_object();
    let filter = &params["calendarFilter"];
    let metric = ActivityMetric::from_name(text(&params["metric"])).unwrap();
    let end_month = text(&filter["endMonthIso"]);
    let window = calendar::calendar_window(zone, num(&filter["monthsToShow"]) as u32, end_month, d.now);
    let daily = daily_rows(&d.raw["daily"]);
    let rows = session_rows(&d.raw["sessions"]);
    let grid = calendar::build_calendar_grid(
        zone,
        &CalendarInput {
            daily: &daily,
            sessions: &rows,
            date_from_iso: &window.date_from_iso,
            date_to_iso: &window.date_to_iso,
            value_metric: metric,
            normalization: CalendarNormalization::from_name(text(&filter["normalization"])).unwrap(),
        },
    );
    check_items(call, &calendar::calendar_items(catalog, LOCALE, &grid.summary));
    let extra = &call.result["extra"];
    let titles: Vec<String> = (0..calendar::CALENDAR_DOW_COUNT)
        .flat_map(|dow| grid.weeks.iter().filter_map(move |week| week[dow].as_ref()))
        .map(|cell| calendar::calendar_cell_tooltip(catalog, LOCALE, cell, metric))
        .collect();
    check(&extra["titles"], titles, call.context());
    let months: Vec<Value> = calendar::month_label_texts(catalog, &grid.month_labels)
        .into_iter()
        .zip(&grid.month_labels)
        .map(|(label, m)| json!([label, (m.week_index + 2).to_string()]))
        .collect();
    check(&extra["months"], months, call.context());
    let (previous, next) = calendar::calendar_navigation(zone, &daily, &window, end_month, d.now);
    check(&extra["previousDisabled"], !previous, call.context());
    check(&extra["nextDisabled"], !next, call.context());
    let legend =
        format!("0{}", activity::activity_legend_high(catalog, LOCALE, metric, grid.summary.peak_value));
    check(&extra["legend"], legend, call.context());
}

fn rollover_view(d: &Data, call: &Call) {
    let (catalog, zone, range) = (&d.catalog, &d.zone, d.range);
    let rows = rollover_rows(&d.raw["rollover"]);
    let width = bucket_width_ms(range, granularity(&call.arg_object()["granularity"]));
    let period = rollover::effective_sampling_period(&minute_rows(&d.raw["minutes"]));
    let items = rollover::rollover_items(rollover::overall_rollover_ratio(&rows), &period);
    check_items(call, &items);
    let series = rollover::rollover_series(&rollover::bucket_rollover_minutes(zone, &rows, range, width));
    check_rows(call, 0, &["bucketStartMs", "ratioPercent"], json!(series));
    let header = |ms| format_bucket_axis_label(zone, ms, width);
    check_tooltips(
        call,
        0,
        series
            .iter()
            .map(|p| tooltip(&rollover::rollover_point_tooltip(catalog, header(p.bucket_start_ms), p))),
    );
    let reference = rollover::rollover_reference_line(catalog);
    check(
        &chart(call, 0)["referenceLines"],
        vec![json!({"y": reference.y, "label": reference.label})],
        call.context(),
    );
}

fn by_app_view(d: &Data, call: &Call) {
    let bars = by_app::wpm_by_app_bars(&d.catalog, LOCALE, &named_totals(&d.raw["usage"]));
    check_rows(call, 0, &["name", "wpm", "keystrokes"], json!(bars));
    check_tooltips(call, 0, bars.iter().map(|b| tooltip(&b.tooltip)));
}

fn app_usage_view(d: &Data, call: &Call) {
    let slices = by_app::app_usage_slices(&d.catalog, LOCALE, Theme::Dark, &named_totals(&d.raw["usage"]));
    check_rows(call, 0, &["name", "value", "isUnknown"], json!(slices));
    check_tooltips(call, 0, slices.iter().map(|s| tooltip(&s.tooltip)));
    check_fills(call, 0, slices.iter().map(|s| s.color));
}

fn today_of(call: &Call) -> &str {
    text(&call.arg_object()["today"])
}

fn streak_view(d: &Data, call: &Call) {
    let settings = GoalSettings::from_value(Some(&js(&d.raw["goals"])));
    let map = streak::by_date(&daily_rows(&d.raw["daily"]));
    let (history, current) = (settings.history(), settings.current());
    let progress = streak::goal_cycle_progress(&d.zone, &map, history, current, today_of(call));
    let longest = streak::longest_streak(&d.zone, &map, history, current);
    let mut items = streak::streak_goal_items(&d.catalog, &progress, longest);
    // The goal card holds the goal's editor, not a text.
    if let Some(goal) = items.iter_mut().find(|i| i.label_key == "analyze.streakGoal.goalLabel") {
        goal.value.clear();
    }
    check_items(call, &items);
}

fn achievements_view(d: &Data, call: &Call) {
    let settings = GoalSettings::from_value(Some(&js(&d.raw["goals"])));
    let map = streak::by_date(&daily_rows(&d.raw["daily"]));
    let achievements =
        streak::detect_goal_achievements(&d.zone, &map, settings.history(), settings.current());
    let mut rows =
        vec![["Period", "Goal", "Days", "Total keystrokes", "Avg / day"].map(str::to_owned).to_vec()];
    rows.extend(
        streak::achievement_rows(&d.catalog, LOCALE, &achievements)
            .into_iter()
            .map(|r| vec![r.period, r.goal, r.days, r.total, r.average]),
    );
    check(&call.result["extra"]["tables"], rows, call.context());
}

fn profile_view(d: &Data, call: &Call, empty: bool) {
    let params = call.arg_object();
    let daily = if empty { Vec::new() } else { daily_rows(&d.raw["daily"]) };
    let entries = if empty { Vec::new() } else { bigram_entries(&d.raw["bigrams"]) };
    let minutes = if empty { Vec::new() } else { minute_rows(&d.raw["minutes"]) };
    let results: Vec<TypingTestResult> = if empty {
        Vec::new()
    } else {
        list(&d.raw["results"]).iter().filter_map(|r| TypingTestResult::from_value(&js(r))).collect()
    };
    let snapshot = (!empty && params["hasSnapshot"].as_bool().unwrap()).then_some(&d.snapshot);
    let fingers: KeycodeFingers = bigram::snapshot_finger_map(&d.table, snapshot, Some(&d.fingers));
    let today = if empty { streak::to_local_date(&d.zone, d.now) } else { today_of(call).to_owned() };
    let scopes = if empty { Vec::new() } else { texts(&params["typingTestScopes"]) };
    let runs = if empty { Vec::new() } else { texts(&params["runIdScopes"]) };
    let profile = profile::typing_profile(
        &d.zone,
        &d.table,
        &ProfileInput {
            daily: &daily,
            today: &today,
            bigrams: &entries,
            minute_stats: &minutes,
            fingers: &fingers,
            snapshot,
            results: &results,
            typing_test_scopes: &scopes,
            run_id_scopes: &runs,
        },
    );
    check_items(call, &profile::typing_profile_items(&d.catalog, &profile));
}

#[test]
fn views_match() {
    let (d, views) = load();
    for call in views.iter().filter(|c| !KEY_VIEWS.contains(&c.function.as_str())) {
        match call.function.as_str() {
            "wpm" => wpm_view(&d, call),
            "interval" => interval_view(&d, call),
            "activity-grid" => activity_grid_view(&d, call),
            "activity-sessions" => sessions_view(&d, call),
            "calendar" => calendar_view(&d, call),
            "rollover" => rollover_view(&d, call),
            "by-app" => by_app_view(&d, call),
            "app-usage" => app_usage_view(&d, call),
            "today" => check_items(
                call,
                &weekly::today_summary_items(
                    &d.catalog,
                    LOCALE,
                    &daily_rows(&d.raw["daily"]),
                    today_of(call),
                ),
            ),
            "weekly" => {
                let report =
                    weekly::compute_weekly_report(&d.zone, &daily_rows(&d.raw["daily"]), today_of(call));
                check_items(call, &weekly::weekly_report_items(&d.catalog, LOCALE, &report));
            }
            "streak" => streak_view(&d, call),
            "achievements" => achievements_view(&d, call),
            "profile" => profile_view(&d, call, false),
            "empty-profile" => profile_view(&d, call, true),
            "empty-today" => {
                let today = streak::to_local_date(&d.zone, d.now);
                check_items(call, &weekly::today_summary_items(&d.catalog, LOCALE, &[], &today));
            }
            "empty-weekly" => {
                let today = streak::to_local_date(&d.zone, d.now);
                let report = weekly::compute_weekly_report(&d.zone, &[], &today);
                check_items(call, &weekly::weekly_report_items(&d.catalog, LOCALE, &report));
            }
            "empty-rollover" => {
                let period = rollover::effective_sampling_period(&[]);
                check_items(call, &rollover::rollover_items(None, &period));
            }
            "empty-duration" => assert!(list(&call.result["items"]).is_empty()),
            other => panic!("no check for the view {other}"),
        }
    }
}
