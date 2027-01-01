// SPDX-License-Identifier: GPL-2.0-or-later
//! The stored filters and saved conditions, the choices derived from them and
//! the filter row's controls, against results recorded once from the earlier
//! app.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_analyze::bigram::{self, RankingNames, SortKey, SortState};
use pipette_analyze::export::{self, CATEGORIES, Category, CsvKind};
use pipette_analyze::filters::*;
use pipette_analyze::labels;
use pipette_analyze::range::{self, Boundaries};
use pipette_analyze::{LocalZone, RangeMs};
use pipette_i18n::{Args, Catalog};
use pipette_js_json::Value as Js;
use pipette_stats::format::format_date_time_ms;
use pipette_stats::locale::Locale;
use pipette_stats::results::TypingTestResult;
use serde_json::{Map, Value, json};

fn t(catalog: &Catalog, key: &str) -> String {
    catalog.t(key, &Args::new())
}

fn optional(value: &Value) -> Option<Js> {
    (!value.is_null()).then(|| js(value))
}

/// The filters a settings file with `saved` restores; `month` is where the
/// calendar ends by default.
fn restored(saved: &Value, month: &str) -> AnalyzeFilters {
    AnalyzeFilters::restore(optional(saved).as_ref(), month)
}

/// The month the recording ran the module in (March 2026).
const MONTH: &str = "2026-03";

fn bounds(value: &Value) -> Option<Boundaries> {
    value.is_object().then(|| Boundaries { lo: num(&value["lo"]), hi: num(&value["hi"]) })
}

fn range_json(range: Option<RangeMs>) -> Value {
    json!(range)
}

fn scopes(value: &Value) -> Vec<DeviceScope> {
    list(value).iter().filter_map(|s| device_scope_from_value(&js(s))).collect()
}

fn filters_json(filters: &AnalyzeFilters) -> Value {
    from_js(&filters.to_value())
}

#[test]
fn stored_filters_and_conditions_match() {
    let catalog = catalog();
    replay(&["state"], |call| {
        let zone: &LocalZone = &call.zone;
        let a = |i| call.arg(i);
        let expected = &call.result;
        // Each arm checks its own result and returns the recorded one.
        match call.function.as_str() {
            "restore" => {
                let saved = restored(a(0), MONTH);
                let tab = AnalysisTab::from_name(text(a(2))).unwrap();
                check(&expected["filters"], filters_json(&saved.effective(Some(tab))), call.context());
                check(&expected["rawApp"], &saved.app_scopes, call.context());
                check(&expected["rawTypingTest"], &saved.typing_test_scopes, call.context());
                check(&expected["rawRun"], &saved.run_id_scopes, call.context());
            }
            "patch" => {
                let field = filter_settings_field(text(a(1)) == "B");
                let patch = json!({"analyze": {field: filters_json(&restored(a(0), MONTH))}});
                check(expected, patch, call.context());
            }
            "save" => {
                let tab = AnalysisTab::from_name(text(a(1))).unwrap();
                let filters = restored(a(0), MONTH);
                let found = filter_snapshot_json(tab, range(a(2)), &filters, None, MONTH);
                check(&expected["json"], found, call.context());
                let summary = (!a(0).is_null()).then(|| {
                    filter_snapshot_summary(
                        "All devices",
                        "",
                        "Current keymap",
                        "2026-01-01 00:00 - 2026-01-02 00:00",
                    )
                });
                check(&expected["summary"], summary, call.context());
            }
            "load" => {
                let payload = parse_filter_snapshot(text(a(0))).unwrap();
                let found = apply_filter_snapshot(&restored(a(1), MONTH), &payload);
                check(&expected["filters"], filters_json(&found), call.context());
                check(&expected["tab"], "summary", call.context());
                check(&expected["range"], payload.range, call.context());
            }
            "parse" => {
                let found = parse_filter_snapshot(text(a(0)));
                check(&expected["loaded"], found.is_ok(), call.context());
                check(&expected["error"], found.err().map(|e| t(&catalog, e.key())), call.context());
            }
            "prefs" => {
                let prefs = pane_prefs(optional(a(0)).as_ref());
                let fingers: Map<String, Value> = prefs
                    .finger_assignments
                    .iter()
                    .map(|(pos, f)| (pos.clone(), f.as_str().into()))
                    .collect();
                check(&expected["fingerAssignments"], fingers, call.context());
                check(&expected["showBenchmark"], prefs.show_benchmark, call.context());
            }
            "derived" => {
                let picked = DistributionSection::from_name(text(a(1))).unwrap();
                let scopes = scopes(a(2));
                let applies = text(a(0)) != "none" && snapshot_applies(&scopes);
                let available = available_distribution_sections(false, applies && text(a(0)) == "tapHold");
                let names: Vec<&str> = available.iter().map(|s| s.as_str()).collect();
                check(&expected["available"], names, call.context());
                let effective = effective_distribution_section(picked, &available);
                check(&expected["effective"], effective.as_str(), call.context());
                check(&expected["applies"], applies, call.context());
                let pruned = (!a(3).is_null())
                    .then(|| {
                        let remotes: Vec<&str> = list(a(3)).iter().map(text).collect();
                        prune_stale_scopes(&scopes, &remotes)
                    })
                    .flatten();
                // The recording hands on the kept scopes, which the earlier app
                // normalizes where it stores them.
                let recorded = (!expected["pruned"].is_null())
                    .then(|| normalize_device_scopes(&self::scopes(&expected["pruned"])));
                assert_eq!(pruned, recorded, "{}", call.context());
            }
            "run-labels" => {
                let results: Vec<TypingTestResult> =
                    list(a(0)).iter().filter_map(|r| TypingTestResult::from_value(&js(r))).collect();
                let history = labels::run_label_map(zone, &results);
                let firsts = [("nameless", 1_773_543_600_000.0), ("unsaved", 1_773_543_595_000.0)];
                let found: Vec<String> = list(a(1))
                    .iter()
                    .map(|id| {
                        let first = firsts.iter().find(|(run, _)| *run == text(id)).map(|f| f.1);
                        labels::run_label(zone, &history, first, text(id))
                    })
                    .collect();
                check(expected, found, call.context());
            }
            "conditions" => {
                let saved: Vec<f64> = list(a(2)).iter().map(num).collect();
                let has = a(0).as_bool().unwrap();
                let keymap = labels::keymap_condition_label(&catalog, zone, has, opt_num(a(1)), &saved);
                check(&expected["keymap"], keymap, call.context());
                let app = labels::app_condition_label(&catalog, &texts(a(3)));
                check(&expected["app"], app, call.context());
            }
            "multi-select" => {
                let offered = texts(a(0));
                let offered: Vec<&str> = offered.iter().map(String::as_str).collect();
                let value = texts(a(1));
                check(&expected["pruned"], labels::prune_selection(&offered, &value), call.context());
                let names = [("a", "Alpha"), ("b", "Beta"), ("c", "Gamma")];
                let shown: Vec<String> = value
                    .iter()
                    .map(|v| {
                        let name = names.iter().find(|n| n.0 == v && offered.contains(&n.0));
                        name.map_or_else(|| v.clone(), |n| n.1.to_owned())
                    })
                    .collect();
                let label = labels::multi_select_label(&catalog, "analyze.filters.appOption", &shown);
                check(&expected["label"], label, call.context());
                let toggled: Vec<Vec<String>> =
                    offered.iter().map(|v| labels::toggle_selection(&value, v)).collect();
                check(&expected["toggled"], toggled, call.context());
            }
            "picker" => {
                let r = range(a(0));
                check(&expected["label"], range::format_picker_range(zone, r), call.context());
                let clocks = [range::format_clock(zone, r.from_ms), range::format_clock(zone, r.to_ms)];
                check(&expected["clocks"], clocks, call.context());
                let (first, last) = range::selectable_days(zone, bounds(a(1)), num(a(2)));
                // The picker takes the start of the first day and the end of
                // the last.
                let recorded = list(&expected["disabled"]);
                let before = recorded.iter().find_map(|m| opt_num(&m[0]));
                assert_eq!(first, before, "{}", call.context());
                let after = recorded.iter().find_map(|m| opt_num(&m[1])).unwrap();
                assert_eq!(last, zone.day_start_ms(after), "{}", call.context());
            }
            "pick-days" => {
                let found = range::range_from_picked_days(
                    zone,
                    range(a(0)),
                    num(a(3)),
                    num(a(4)),
                    bounds(a(1)),
                    num(a(2)),
                );
                check(expected, range_json(found), call.context());
            }
            "pick-clock" => {
                let (current, limits, clock) = (range(a(1)), bounds(a(2)), text(a(4)));
                let shown = if text(a(0)) == "from" { current.from_ms } else { current.to_ms };
                if clock == range::format_clock(zone, shown) {
                    // The input reports changes only.
                    assert!(expected.is_null(), "{}", call.context());
                    return Some(Value::Null);
                }
                let found = if text(a(0)) == "from" {
                    range::range_with_from_time(zone, current, clock, limits)
                } else {
                    range::range_with_to_time(zone, current, clock, limits, num(a(3)))
                };
                check(expected, range_json(found), call.context());
            }
            "timeline" => {
                let saved: Vec<f64> = list(a(0)).iter().map(num).collect();
                let options = range::snapshot_options(&saved, opt_num(a(1)));
                let found = options.latest.map(|latest| {
                    let shown = |ms: f64| pipette_stats::js::number(ms);
                    let mut list = vec![[shown(latest), t(&catalog, "analyze.snapshotTimeline.current")]];
                    let older = options.older.iter();
                    list.extend(older.map(|&ms| [shown(ms), format_date_time_ms(zone, ms)]));
                    json!({"value": options.selected.map(shown), "options": list})
                });
                check(expected, found, call.context());
            }
            "export-files" => {
                let (has_snapshot, has_target) = (a(0).as_bool().unwrap(), !a(1).is_null());
                let view = IntervalViewMode::from_name(text(a(2))).unwrap();
                let available: Vec<Value> = CATEGORIES
                    .iter()
                    .map(|&c| json!([c.as_str(), export::category_available(c, has_snapshot, has_target)]))
                    .collect();
                check(&expected["available"], available, call.context());
                let r = range(a(3));
                let prefix = export::file_prefix(zone, "My Pad (左)", "all", r.from_ms, r.to_ms);
                let picked: &[Category] = &CATEGORIES;
                let names: Vec<String> = export::picked_csv_kinds(picked, has_snapshot, has_target, view)
                    .into_iter()
                    .map(|kind| {
                        let slug = match kind {
                            CsvKind::Summary => "summary",
                            CsvKind::Heatmap => "heatmap-ranking",
                            CsvKind::Wpm => "wpm",
                            CsvKind::Interval if view == IntervalViewMode::Distribution => {
                                "interval-distribution"
                            }
                            CsvKind::Interval => "interval",
                            CsvKind::DurationDistribution => "duration-distribution",
                            CsvKind::Activity => "activity-wpm",
                            CsvKind::Ergonomics => "ergonomics",
                            CsvKind::Layer => "layer",
                            CsvKind::ByApp => "by-app",
                            CsvKind::Bigrams => "bigrams",
                            CsvKind::LayoutComparison => "layout-comparison",
                        };
                        format!("{prefix}_analyze-{slug}")
                    })
                    .collect();
                check(&expected["names"], names, call.context());
            }
            "threshold" => {
                // The callback only runs when the value changes from 0.
                let found = bigram::parse_pair_interval_threshold(text(a(1)));
                assert_eq!(found, opt_num(expected).unwrap_or(0.0), "{}", call.context());
            }
            "bigram-sort" => {
                let entries = bigram_entries(a(0));
                let names = RankingNames { table: &call.table, qmk_by_code: None, vial_protocol: None };
                let (top_limit, slow_limit) = (num(a(1)), num(a(2)));
                let (mut top, mut slow) = (SortState::TOP, SortState::SLOW);
                for step in list(&expected["steps"]) {
                    let column = step["column"].as_i64().unwrap();
                    let key = |columns: &[SortKey]| columns[usize::try_from(column - 2).unwrap()];
                    use SortKey::*;
                    match step["table"].as_i64().unwrap() {
                        0 => top = top.toggled(key(&[Count, AvgIki, Sd, Rollover])),
                        1 => slow = slow.toggled(key(&[Count, AvgIki, Sd, P95, Rollover])),
                        _ => {}
                    }
                    let labels =
                        |rows: Vec<bigram::RankingRow>| rows.into_iter().map(|r| r.label).collect::<Vec<_>>();
                    let pairs = [
                        labels(bigram::top_ranking(Locale::EnUs, &names, &entries, top_limit, top)),
                        labels(bigram::slow_ranking(Locale::EnUs, &names, &entries, slow_limit, 0.0, slow)),
                    ];
                    check(&step["pairs"], pairs, call.context());
                    let headers = list(&step["headers"]);
                    let heading = |index: usize, state: SortState, column: SortKey, name: &str| {
                        let found = format!("{name}{}", state.indicator(column));
                        assert_eq!(headers[index], json!(found), "step {step}");
                    };
                    heading(2, top, Count, "Count");
                    heading(3, top, AvgIki, "Avg IKI");
                    heading(4, top, Sd, "SD");
                    heading(5, top, Rollover, "Rollover");
                    heading(8, slow, Count, "Count");
                    heading(9, slow, AvgIki, "Avg IKI");
                    heading(11, slow, P95, "p95 IKI");
                }
                let limits = list(&expected["limits"]);
                check(&limits[0], bigram::list_limit_options(top_limit as u32), call.context());
                check(&limits[2], bigram::list_limit_options(slow_limit as u32), call.context());
            }
            _ => return None,
        }
        Some(untagged(expected))
    });
}
