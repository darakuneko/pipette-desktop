// SPDX-License-Identifier: GPL-2.0-or-later
//! The trend, activity, session, streak and summary calculations against the
//! recorded calls of the TypeScript modules.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_analyze::activity::{self, ActivityCell, KeystrokesSummary, WpmCellSummary};
use pipette_analyze::bucket::{self, BucketedMinuteStats};
use pipette_analyze::calendar::{self, CalendarInput};
use pipette_analyze::error_proxy;
use pipette_analyze::filters::{ActivityMetric, CalendarNormalization};
use pipette_analyze::interval::{self, build_interval_histogram, build_interval_time_series_summary};
use pipette_analyze::labels::{self, DeviceInfos, FilterConditionInput, LoadingState};
use pipette_analyze::range::{self, Boundaries};
use pipette_analyze::rollover;
use pipette_analyze::sessions::{self, SessionSummary};
use pipette_analyze::streak::{self, DailyKeystrokes, GoalHistoryEntry, GoalPair};
use pipette_analyze::weekly;
use pipette_analyze::wpm;
use pipette_analyze::{SummaryItem, filters};
use pipette_i18n::Catalog;
use pipette_stats::bucket::{pick_bucket_ms, snap_bucket_start_local};
use pipette_stats::locale::Locale;
use serde_json::{Value, json};

fn item(item: &SummaryItem) -> Value {
    let mut out = json!({"labelKey": item.label_key, "value": item.value});
    let o = out.as_object_mut().unwrap();
    if let Some(context) = &item.context {
        o.insert("context".into(), context.as_str().into());
    }
    if let Some(key) = item.description_key {
        o.insert("descriptionKey".into(), key.into());
    }
    out
}

fn items(list: &[SummaryItem]) -> Value {
    list.iter().map(item).collect()
}

fn cell(v: &Value) -> Option<ActivityCell> {
    v.is_object().then(|| ActivityCell {
        dow: num(&v["dow"]) as u32,
        hour: num(&v["hour"]) as u32,
        keystrokes: num(&v["keystrokes"]),
        active_ms: num(&v["activeMs"]),
        wpm: num(&v["wpm"]),
        qualified: v["qualified"].as_bool().unwrap(),
    })
}

fn bucketed(v: &Value) -> BucketedMinuteStats {
    let o = |key: &str| opt_num(&v[key]);
    BucketedMinuteStats {
        bucket_start_ms: num(&v["bucketStartMs"]),
        keystrokes: num(&v["keystrokes"]),
        active_ms: num(&v["activeMs"]),
        interval_min_ms: o("intervalMinMs"),
        interval_p25_ms: o("intervalP25Ms"),
        interval_p50_ms: o("intervalP50Ms"),
        interval_p75_ms: o("intervalP75Ms"),
        interval_max_ms: o("intervalMaxMs"),
    }
}

fn history(v: &Value) -> Vec<GoalHistoryEntry> {
    list(v)
        .iter()
        .map(|e| GoalHistoryEntry {
            days: num(&e["days"]),
            keystrokes: num(&e["keystrokes"]),
            effective_from: text(&e["effectiveFrom"]).to_owned(),
        })
        .collect()
}

fn goal(v: &Value) -> GoalPair {
    GoalPair { days: num(&v["days"]), keystrokes: num(&v["keystrokes"]) }
}

fn daily_map(v: &Value) -> DailyKeystrokes {
    entries(v).iter().map(|(date, keys)| (text(date).to_owned(), num(keys))).collect()
}

fn boundaries(v: &Value) -> Option<Boundaries> {
    v.is_object().then(|| Boundaries { lo: num(&v["lo"]), hi: num(&v["hi"]) })
}

fn saved_ats(v: &Value) -> Vec<f64> {
    list(v).iter().map(|s| num(&s["savedAt"])).collect()
}

#[test]
fn trend_calculations_match() {
    replay(
        &[
            "analyze-wpm",
            "analyze-bucket",
            "analyze-error-proxy",
            "analyze-histogram",
            "analyze-rollover",
            "analyze-sessions",
        ],
        |call| {
            let zone = &call.zone;
            let a = |i| call.arg(i);
            Some(match call.function.as_str() {
                "buildHourOfDayWpm" => json!(wpm::build_hour_of_day_wpm(
                    zone,
                    &minute_rows(&a(0)["rows"]),
                    range(&a(0)["range"]),
                    num(&a(0)["minActiveMs"]),
                )),
                "buildWpmTimeSeriesSummary" => json!(wpm::wpm_summary(
                    zone,
                    &minute_rows(&a(0)["rows"]),
                    range(&a(0)["range"]),
                    num(&a(0)["bucketMs"]),
                    num(&a(0)["minActiveMs"]),
                )),
                "buildWpmTimeSeriesSummaryFromBuckets" => {
                    let buckets: Vec<_> = list(a(0)).iter().map(bucketed).collect();
                    json!(wpm::wpm_summary_from_buckets(&buckets, num(a(1))))
                }
                "bucketMinuteStats" => {
                    json!(bucket::bucket_minute_stats(zone, &minute_rows(a(0)), range(a(1)), num(a(2))))
                }
                "pickBucketMs" => {
                    let target = opt_num(a(1)).unwrap_or(40.0);
                    let r = range(a(0));
                    json!(pick_bucket_ms(r.from_ms, r.to_ms, target))
                }
                "snapBucketStartLocal" => json!(snap_bucket_start_local(zone, num(a(0)), num(a(1)))),
                "buildBksRateBuckets" => json!(error_proxy::build_bks_rate_buckets(
                    zone,
                    &bks_rows(&a(0)["bksRows"]),
                    &minute_rows(&a(0)["minuteRows"]),
                    range(&a(0)["range"]),
                    num(&a(0)["bucketMs"]),
                )),
                "rhythmBandForMs" => json!(interval::rhythm_band_for_ms(num(a(0)))),
                "findBinIndex" => json!(interval::find_bin_index(num(a(0)))),
                "buildIntervalHistogram" => json!(build_interval_histogram(&minute_rows(a(0)), range(a(1)))),
                "buildIntervalTimeSeriesSummary" => {
                    json!(build_interval_time_series_summary(&minute_rows(a(0)), range(a(1))))
                }
                "rolloverRatio" => json!(rollover::rollover_ratio(num(a(0)), opt_num(a(1)))),
                "overallRolloverRatio" => json!(rollover::overall_rollover_ratio(&rollover_rows(a(0)))),
                "bucketRolloverMinutes" => json!(rollover::bucket_rollover_minutes(
                    zone,
                    &rollover_rows(a(0)),
                    range(a(1)),
                    num(a(2)),
                )),
                "effectiveSamplingPeriod" => json!(rollover::effective_sampling_period(&minute_rows(a(0)))),
                "formatRolloverTooltipValue" => json!(rollover::format_rollover_tooltip_value(opt_num(a(0)))),
                "findSessionBinIndex" => json!(sessions::find_session_bin_index(num(a(0)))),
                "buildSessionHistogram" => json!(sessions::build_session_histogram(&session_rows(a(0)))),
                _ => return None,
            })
        },
    );
}

#[test]
fn activity_calculations_match() {
    let catalog = Catalog::english();
    replay(&["analyze-activity", "analyze-activity-format", "analyze-activity-calendar"], |call| {
        let zone = &call.zone;
        let a = |i| call.arg(i);
        Some(match call.function.as_str() {
            "buildActivityGrid" => json!(activity::build_activity_grid(
                zone,
                &minute_rows(&a(0)["rows"]),
                range(&a(0)["range"]),
                num(&a(0)["minActiveMs"]),
            )),
            "toKeystrokesItems" => {
                let s = a(0);
                let summary = KeystrokesSummary {
                    total_keystrokes: num(&s["totalKeystrokes"]),
                    active_ms: num(&s["activeMs"]),
                    peak_cell: cell(&s["peakCell"]),
                    most_frequent_dow: s["mostFrequentDow"].is_object().then(|| activity::DowTotal {
                        dow: num(&s["mostFrequentDow"]["dow"]) as u32,
                        keystrokes: num(&s["mostFrequentDow"]["keystrokes"]),
                    }),
                    most_frequent_hour: s["mostFrequentHour"].is_object().then(|| activity::HourTotal {
                        hour: num(&s["mostFrequentHour"]["hour"]) as u32,
                        keystrokes: num(&s["mostFrequentHour"]["keystrokes"]),
                    }),
                    active_cells: num(&s["activeCells"]) as u32,
                };
                items(&activity::keystrokes_items(&catalog, Locale::EnUs, &summary))
            }
            "toWpmItems" => {
                let s = a(0);
                let summary = WpmCellSummary {
                    total_keystrokes: num(&s["totalKeystrokes"]),
                    active_ms: num(&s["activeMs"]),
                    overall_wpm: num(&s["overallWpm"]),
                    peak_cell: cell(&s["peakCell"]),
                    lowest_cell: cell(&s["lowestCell"]),
                    active_cells: num(&s["activeCells"]) as u32,
                };
                items(&activity::wpm_cell_items(&catalog, &summary))
            }
            "toSessionsItems" => {
                let s = a(0);
                let summary = SessionSummary {
                    session_count: num(&s["sessionCount"]),
                    total_duration_ms: num(&s["totalDurationMs"]),
                    mean_duration_ms: opt_num(&s["meanDurationMs"]),
                    median_duration_ms: opt_num(&s["medianDurationMs"]),
                    longest_duration_ms: opt_num(&s["longestDurationMs"]),
                    shortest_duration_ms: opt_num(&s["shortestDurationMs"]),
                };
                items(&sessions::session_items(Locale::EnUs, &summary))
            }
            "buildCalendarGrid" => {
                let daily = daily_rows(&a(0)["daily"]);
                let rows = session_rows(&a(0)["sessions"]);
                let grid = calendar::build_calendar_grid(
                    zone,
                    &CalendarInput {
                        daily: &daily,
                        sessions: &rows,
                        date_from_iso: text(&a(0)["dateFromIso"]),
                        date_to_iso: text(&a(0)["dateToIso"]),
                        value_metric: ActivityMetric::from_name(text(&a(0)["valueMetric"])).unwrap(),
                        normalization: CalendarNormalization::from_name(text(&a(0)["normalization"]))
                            .unwrap(),
                    },
                );
                let cells: Vec<Value> = grid.cells().map(|c| json!([c.date, c])).collect();
                let mut out = json!(grid);
                let by_date: serde_json::Map<String, Value> =
                    cells.iter().map(|p| (text(&p[0]).to_owned(), p[1].clone())).collect();
                out.as_object_mut().unwrap().insert("cellsByDate".into(), by_date.into());
                out
            }
            _ => return None,
        })
    });
}

#[test]
fn streak_and_weekly_calculations_match() {
    replay(&["analyze-streak-goal", "analyze-filter-defaults", "analyze-weekly-report"], |call| {
        let zone = &call.zone;
        let a = |i| call.arg(i);
        Some(match call.function.as_str() {
            "toLocalDate" => json!(streak::to_local_date(zone, num(a(0)))),
            "toLocalMonth" => json!(streak::to_local_month(zone, num(a(0)))),
            "shiftLocalDate" => json!(streak::shift_local_date(zone, text(a(0)), num(a(1)) as i64)),
            "shiftLocalMonth" => json!(streak::shift_local_month(zone, text(a(0)), num(a(1)) as i64)),
            "parseLocalDate" => {
                json!(streak::parse_local_date(zone, text(a(0))).map(|ms| json!({"$date": ms})))
            }
            "daysBetween" => json!(streak::days_between(zone, text(a(0)), text(a(1)))),
            "byDate" => json!(streak::by_date(&daily_rows(a(0)))),
            "filterDailyWindow" => {
                json!(
                    streak::filter_daily_window(&daily_rows(a(0)), text(a(1)), text(a(2)))
                        .iter()
                        .map(|d| json!({"date": d.date, "keystrokes": d.keystrokes, "activeMs": d.active_ms}))
                        .collect::<Vec<_>>()
                )
            }
            "resolveGoalAt" => json!(streak::resolve_goal_at(zone, &history(a(0)), goal(a(1)), text(a(2)))),
            "calcLongestStreak" => {
                json!(streak::longest_streak(zone, &daily_map(a(0)), &history(a(1)), goal(a(2))))
            }
            "detectGoalAchievements" => {
                json!(streak::detect_goal_achievements(zone, &daily_map(a(0)), &history(a(1)), goal(a(2)),))
            }
            "calcGoalCycleProgress" => json!(streak::goal_cycle_progress(
                zone,
                &daily_map(a(0)),
                &history(a(1)),
                goal(a(2)),
                text(a(3)),
            )),
            "computeWeeklyReport" => {
                json!(weekly::compute_weekly_report(zone, &daily_rows(a(0)), text(a(1))))
            }
            _ => return None,
        })
    });
}

#[test]
fn filter_values_match() {
    use filters::*;
    replay(&["analyze-filters", "clamp-range", "analyze-loading-phase", "filter-labels"], |call| {
        let zone = &call.zone;
        let a = |i| call.arg(i);
        let catalog = Catalog::english();
        let scopes =
            |v: &Value| list(v).iter().filter_map(|s| device_scope_from_value(&js(s))).collect::<Vec<_>>();
        let devices = |v: &Value| {
            let info = |d: &Value| pipette_typing_analytics_db::RemoteDeviceInfo {
                machine_hash: text(&d["machineHash"]).to_owned(),
                os_platform: text(&d["osPlatform"]).to_owned(),
                os_release: text(&d["osRelease"]).to_owned(),
            };
            DeviceInfos {
                own: v["own"].is_object().then(|| info(&v["own"])),
                remotes: list(&v["remotes"]).iter().map(info).collect(),
            }
        };
        Some(match call.function.as_str() {
            "parseDeviceScope" => json!(device_scope_from_value(&js(a(0)))),
            "scopeToSelectValue" => json!(device_scope_from_value(&js(a(0))).unwrap().select_value()),
            "scopeFromSelectValue" => json!(DeviceScope::from_select_value(text(a(0)))),
            "primaryDeviceScope" => json!(primary_device_scope(&scopes(a(0)))),
            "deviceScopesEqual" => json!(scopes(a(0)) == scopes(a(1))),
            "appScopesEqual" => json!(texts(a(0)) == texts(a(1))),
            "normalizeDeviceScopes" => json!(normalize_device_scopes(&scopes(a(0)))),
            "normalizeAppScopes" => json!(normalize_app_scopes(&texts(a(0)))),
            "parseFilterDimension" => json!(parse_filter_dimension(Some(&js(a(0))))),
            "distributionForcesOwnDevice" => {
                json!(distribution_forces_own_device(IntervalViewMode::from_name(text(a(0))).unwrap()))
            }
            "getSnapshotBoundaries" => {
                json!(range::snapshot_boundaries(opt_num(a(0)), &saved_ats(a(1)), num(a(2))))
            }
            "rangeForSnapshot" => json!(range::range_for_snapshot(num(a(0)), &saved_ats(a(1)), num(a(2)))),
            "clampRangeToBoundaries" => {
                json!(range::clamp_range_to_boundaries(common::range(a(0)), boundaries(a(1))))
            }
            "resolveAnalyzeLoadingPhase" => {
                let flag = |key: &str| a(0)[key].as_bool().unwrap();
                json!(labels::loading_phase(LoadingState {
                    keyboards_loading: flag("keyboardsLoading"),
                    filters_ready: flag("filtersReady"),
                    syncing: flag("syncing"),
                    snapshot_loading: flag("snapshotLoading"),
                    summaries_loading: flag("summariesLoading"),
                    fingers_loading: flag("fingersLoading"),
                    remote_hashes_loading: flag("remoteHashesLoading"),
                }))
            }
            "buildDeviceLabel" => json!(labels::device_label(
                &catalog,
                &device_scope_from_value(&js(a(1))).unwrap(),
                &devices(a(2)),
            )),
            "buildPeriodLabel" => json!(labels::period_label(zone, common::range(a(0)))),
            "buildFilterConditionLabels" => {
                let i = a(1);
                json!(labels::filter_condition_labels(
                    &catalog,
                    zone,
                    &FilterConditionInput {
                        keyboard_name: i["keyboardName"].as_str(),
                        device_scope: &device_scope_from_value(&js(&i["deviceScope"])).unwrap(),
                        devices: &devices(&i["deviceInfos"]),
                        filter_dimension: parse_filter_dimension(Some(&js(&i["filterDimension"]))),
                        app_scopes: &texts(&i["appScopes"]),
                        typing_test_scopes: &texts(&i["typingTestScopes"]),
                        run_labels: &texts(&i["runLabels"]),
                        range: common::range(&i["range"]),
                    },
                ))
            }
            _ => return None,
        })
    });
}
