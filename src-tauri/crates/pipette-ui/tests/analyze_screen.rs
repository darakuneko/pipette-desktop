// SPDX-License-Identifier: GPL-2.0-or-later
//! The Analyze screen: what it reads and when, the Summary and WPM views,
//! the filters and what is saved.

mod analyze_support;

use analyze_support::{Stub, lock, open, open_with};
use std::time::Duration;

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use pipette_analyze::filters::{DeviceScope, WpmViewMode};
use pipette_analyze::tapping_term::ConnectedTappingTerm;
use pipette_js_json::Value;
use pipette_ui::analyze::Query;
use pipette_ui::metrics::TOOLTIP_DELAY_MS;

fn stat(key: &str) -> gpui_kit::SharedString {
    format!("analyze-stat-{key}").into()
}

const TODAY_KEYS: &str = "analyze.summary.today.keystrokesLabel";

#[gpui_kit::test]
fn opens_on_the_summary_of_the_first_keyboard(cx: &mut TestAppContext) {
    let fixture = open(cx);
    assert_eq!(fixture.label(cx, stat(TODAY_KEYS)), "Keystrokes: 3,384 keys");
    assert_eq!(fixture.label(cx, stat("analyze.summary.today.wpmLabel")), "WPM: 75.2");
    let chip = fixture.label(cx, "analyze-filter-chip");
    assert!(chip.contains("Board One · linux - 6.1 (aaaaaaaa) · All apps"), "{chip}");
    assert!(fixture.exists(cx, "analyze-streak-goal"));
}

#[gpui_kit::test]
fn a_query_is_sent_once(cx: &mut TestAppContext) {
    let fixture = open(cx);
    let daily = |q: &Query| matches!(q, Query::Daily { .. });
    fixture.click(cx, "analyze-tab-wpm");
    fixture.click(cx, "analyze-tab-summary");
    fixture.click(cx, "analyze-tab-wpm");
    assert!(fixture.exists(cx, "analyze-wpm-chart"));
    assert_eq!(fixture.stub.asked(daily), 1);
    assert_eq!(fixture.stub.asked(|q| matches!(q, Query::Peaks { .. })), 1);
}

#[gpui_kit::test]
fn an_answer_for_a_keyboard_left_behind_is_not_shown(cx: &mut TestAppContext) {
    let stub = Stub { hold: true.into(), ..Stub::default() };
    let fixture = open_with(cx, stub);
    assert_eq!(fixture.label(cx, "analyze-loading"), "Loading keyboards…");
    let rows = |q: &Query| matches!(q, Query::Daily { .. } | Query::Minutes { .. } | Query::Bigrams { .. });
    // Everything but the first keyboard's rows.
    for _ in 0..4 {
        fixture.stub.release(|q| !rows(q));
        fixture.frame(cx);
    }
    assert!(fixture.exists(cx, "analyze-loading"));
    let screen = fixture.screen.clone();
    fixture.with(cx, |window, cx| {
        screen.update(cx, |screen, cx| screen.show_keyboard("kb2".into(), window, cx));
    });
    for _ in 0..4 {
        fixture.stub.release(|q| !matches!(q, Query::Daily { scope } if scope.uid == "kb1"));
        fixture.frame(cx);
    }
    assert_eq!(fixture.label(cx, stat(TODAY_KEYS)), "Keystrokes: 1,692 keys");
    fixture.stub.release(|_| true);
    fixture.frame(cx);
    assert_eq!(fixture.label(cx, stat(TODAY_KEYS)), "Keystrokes: 1,692 keys");
}

#[gpui_kit::test]
fn the_wpm_view_draws_a_trend_or_the_hours(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-wpm");
    assert!(fixture.exists(cx, "analyze-wpm-chart"));
    assert!(fixture.exists(cx, "analyze-wpm-chart-legend-bksPercent"));
    assert_eq!(
        fixture.label(cx, stat("analyze.wpm.timeSeries.summary.totalKeystrokes")),
        "Total keystrokes: 900"
    );
    fixture.choose(cx, "analyze-filter-wpm-view-mode", &["down", "enter"]);
    assert!(!fixture.exists(cx, "analyze-wpm-chart-legend-wpm"));
    assert_eq!(fixture.label(cx, stat("analyze.wpm.timeOfDay.summary.activeHours")), "Active hours: 1 / 24");
    let written = fixture.stub.last_written();
    let mode = written.as_object().and_then(|a| a.get("filters")?.as_object()?.get("wpm")?.as_object());
    assert_eq!(mode.and_then(|w| w.get("viewMode")?.as_str()), Some(WpmViewMode::TimeOfDay.as_str()));
}

#[gpui_kit::test]
fn a_pointer_move_shows_the_point_and_builds_nothing(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-wpm");
    let built = fixture.screen.read_with(cx, |screen, _| screen.models_built());
    let asked = lock(&fixture.stub.asked).len();
    fixture.hover(cx, "analyze-wpm-chart-plot");
    let tip = fixture.label(cx, "analyze-chart-tip");
    // The point nearest the middle of the week is three days old.
    assert_eq!(tip, "10-16 00:00\nBksp %: 0.0%\nWPM: 50");
    fixture.hover(cx, "analyze-tab-wpm");
    assert!(!fixture.exists(cx, "analyze-chart-tip"));
    assert_eq!(fixture.screen.read_with(cx, |screen, _| screen.models_built()), built);
    assert_eq!(lock(&fixture.stub.asked).len(), asked);
}

#[gpui_kit::test]
fn a_click_on_the_legend_hides_its_series(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-wpm");
    fixture.click(cx, "analyze-wpm-chart-legend-bksPercent");
    fixture.hover(cx, "analyze-wpm-chart-plot");
    let tip = fixture.label(cx, "analyze-chart-tip");
    assert!(tip.contains("WPM: ") && !tip.contains("Bksp"), "{tip}");
}

#[gpui_kit::test]
fn the_dialog_changes_the_device_and_saves_it(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-filter-chip");
    fixture.choose(cx, "analyze-filter-device", &["down", "enter"]);
    assert!(lock(&fixture.stub.written).is_empty());
    fixture.click(cx, "analyze-filter-modal-apply");
    assert!(!fixture.exists(cx, "analyze-filter-modal-apply"));
    let hash = DeviceScope::Hash("bbbbbbbbbbbb".into());
    let narrowed = |q: &Query| matches!(q, Query::Daily { scope } if scope.device == hash);
    assert_eq!(fixture.stub.asked(narrowed), 1);
    let chip = fixture.label(cx, "analyze-filter-chip");
    assert!(chip.contains("win32 - 10 (bbbbbbbb)"), "{chip}");
    let written = fixture.stub.last_written();
    let scopes = written.as_object().and_then(|a| a.get("filters")?.as_object()?.get("deviceScopes"));
    assert_eq!(
        scopes.map(pipette_js_json::stringify).as_deref(),
        Some(r#"[{"kind":"hash","machineHash":"bbbbbbbbbbbb"}]"#)
    );
}

#[gpui_kit::test]
fn a_confirmed_goal_retires_the_old_one(cx: &mut TestAppContext) {
    let fixture = open(cx);
    assert!(!fixture.exists(cx, "analyze-streak-goal-warning"));
    fixture.click(cx, "analyze-streak-goal-days");
    fixture.with(cx, |window, cx| {
        use gpui_kit::test::TestWindowExt as _;
        window.press("secondary-a", cx);
        window.input("3", cx);
    });
    fixture.frame(cx);
    assert!(fixture.exists(cx, "analyze-streak-goal-warning"));
    fixture.click(cx, "analyze-streak-goal-days-confirm");
    let written = fixture.stub.last_written();
    let analyze = written.as_object().expect("an object");
    assert_eq!(analyze.get("goalDays"), Some(&Value::Number(3.)));
    let history = analyze.get("goalHistory").map(pipette_js_json::stringify);
    assert_eq!(
        history.as_deref(),
        Some(r#"[{"days":10,"keystrokes":1000,"effectiveFrom":"2026-10-19T02:49:00.000Z"}]"#)
    );
    assert!(!fixture.exists(cx, "analyze-streak-goal-warning"));
}

#[gpui_kit::test]
fn a_period_without_typing_says_so(cx: &mut TestAppContext) {
    let fixture = open_with(cx, Stub { empty: true.into(), ..Stub::default() });
    fixture.click(cx, "analyze-tab-wpm");
    assert_eq!(fixture.label(cx, "analyze-wpm-empty"), "No data for the selected period.");
}

#[gpui_kit::test]
fn a_failed_read_is_reported(cx: &mut TestAppContext) {
    let fixture = open_with(cx, Stub { failing: true.into(), ..Stub::default() });
    assert_eq!(fixture.label(cx, "analyze-error"), "the cache is broken");
}

#[gpui_kit::test]
fn the_trend_does_not_wait_for_the_backspaces(cx: &mut TestAppContext) {
    let fixture = open_with(cx, Stub { hold: true.into(), ..Stub::default() });
    let slow = |q: &Query| matches!(q, Query::Backspaces { .. } | Query::Peaks { .. });
    let answer_the_rest = |cx: &mut TestAppContext| {
        for _ in 0..4 {
            fixture.stub.release(|q| !slow(q));
            fixture.frame(cx);
        }
    };
    answer_the_rest(cx);
    fixture.click(cx, "analyze-tab-wpm");
    answer_the_rest(cx);
    assert!(fixture.exists(cx, "analyze-wpm-chart"));
    let bksp = stat("analyze.wpm.timeSeries.summary.totalBackspaces");
    assert!(!fixture.exists(cx, bksp.clone()));
    fixture.hover(cx, "analyze-wpm-chart-plot");
    let tip = fixture.label(cx, "analyze-chart-tip");
    assert!(tip.contains("Bksp %: —\nWPM: "), "{tip}");
    // The backspaces are asked for once the peaks are in.
    for _ in 0..2 {
        fixture.stub.release(slow);
        fixture.frame(cx);
    }
    assert_eq!(fixture.label(cx, bksp), "Total Bksp: 7");
}

#[gpui_kit::test]
fn the_interval_tab_draws_the_trend_the_rollover_and_the_distributions(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-interval");
    assert!(fixture.exists(cx, "analyze-interval-chart"));
    assert!(fixture.exists(cx, "analyze-rollover-chart"));
    assert_eq!(fixture.label(cx, stat("analyze.rollover.stat.title")), "Observed rollover rate: 30.0%");
    fixture.choose(cx, "analyze-filter-interval-view-mode", &["down", "enter"]);
    assert!(!fixture.exists(cx, "analyze-rollover-chart"));
    // Every minute of the stub lacks its quartiles.
    assert_eq!(fixture.label(cx, "analyze-interval-empty"), "No data for the selected period.");
    fixture.choose(cx, "analyze-filter-interval-distribution-section", &["down", "enter"]);
    assert!(fixture.exists(cx, "analyze-duration-chart"));
    assert_eq!(fixture.label(cx, stat("analyze.duration.stat.samples")), "Samples: 400");
}

#[gpui_kit::test]
fn the_advisor_waits_for_the_keyboard_to_connect(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-interval");
    fixture.choose(cx, "analyze-filter-interval-view-mode", &["down", "enter"]);
    fixture.choose(cx, "analyze-filter-interval-distribution-section", &["end", "enter"]);
    assert!(fixture.exists(cx, "analyze-tapping-term-guidance"));
    assert_eq!(fixture.stub.asked(|q| matches!(q, Query::MatrixCells { .. })), 0);
    let screen = fixture.screen.clone();
    fixture.with(cx, |window, cx| {
        let term = ConnectedTappingTerm { term_ms: 200., reported: true };
        screen.update(cx, |screen, cx| screen.set_connected_term(Some(("kb1".into(), term)), window, cx));
    });
    fixture.frame(cx);
    assert_eq!(fixture.label(cx, stat("analyze.tappingTerm.stat.samples")), "Samples: 400");
}

#[gpui_kit::test]
fn the_activity_tab_draws_the_grid_the_sessions_and_the_calendar(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-activity");
    assert!(fixture.exists(cx, "analyze-activity-grid"));
    assert_eq!(
        fixture.label(cx, stat("analyze.activity.keystrokes.summary.activeCells")),
        "Active cells: 3 / 168"
    );
    fixture.choose(cx, "analyze-filter-activity-metric", &["end", "enter"]);
    assert!(fixture.exists(cx, "analyze-activity-sessions"));
    fixture.choose(cx, "analyze-filter-activity-view", &["down", "enter"]);
    assert!(fixture.exists(cx, "analyze-activity-calendar"));
    let prev = fixture.with(cx, |window, _| window.find("analyze-activity-calendar-prev").disabled());
    assert_eq!(prev, Some(true));
}

#[gpui_kit::test]
fn the_by_app_tab_draws_both_charts(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-byApp");
    assert!(fixture.exists(cx, "analyze-app-usage"));
    fixture.hover(cx, "analyze-wpm-by-app");
    let tip = fixture.label(cx, "analyze-chart-tip");
    assert!(tip.starts_with("Code\n") || tip.starts_with("Slack\n"), "{tip}");
}

#[gpui_kit::test]
fn the_heatmap_tab_shows_a_keyboard_for_each_picked_layer(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-keyHeatmap");
    assert!(fixture.exists(cx, "analyze-keyheatmap-layer-panel-0"));
    assert!(fixture.label(cx, "analyze-keyheatmap-rank-0-0").starts_with("B "));
    fixture.click(cx, "analyze-keyheatmap-layer-1");
    assert!(fixture.exists(cx, "analyze-keyheatmap-layer-panel-1"));
    assert_eq!(fixture.stub.asked(|q| matches!(q, Query::LayerHeat { .. })), 2);
    // Two picks bond the layers into one ranking.
    fixture.click(cx, "analyze-keyheatmap-layer-panel-0");
    fixture.click(cx, "analyze-keyheatmap-layer-panel-1");
    let written = fixture.stub.last_written();
    let groups = written.as_object().and_then(|a| a.get("filters")?.as_object()?.get("heatmap")?.as_object());
    assert_eq!(
        groups.and_then(|h| h.get("groups")).map(pipette_js_json::stringify).as_deref(),
        Some("[[0,1]]")
    );
    fixture.click(cx, "analyze-keyheatmap-mode-duration");
    assert!(fixture.label(cx, "analyze-keyheatmap-notes").contains('5'));
    assert!(fixture.label(cx, "analyze-keyheatmap-rank-0-0").contains("400"));
}

#[gpui_kit::test]
fn the_cells_of_the_grid_wait_before_their_tooltip(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-activity");
    // The middle of the grid: Wednesday noon.
    fixture.hover(cx, "analyze-activity-grid");
    assert!(!fixture.exists(cx, "analyze-chart-tip"));
    cx.executor().advance_clock(Duration::from_millis(TOOLTIP_DELAY_MS));
    fixture.frame(cx);
    let tip = fixture.label(cx, "analyze-chart-tip");
    assert!(tip.starts_with("Wed 1") && tip.ends_with("keys"), "{tip}");
}

#[gpui_kit::test]
fn each_app_chart_shows_when_its_own_rows_are_in(cx: &mut TestAppContext) {
    let fixture = open_with(cx, Stub { hold: true.into(), ..Stub::default() });
    let slow = |q: &Query| matches!(q, Query::WpmByApp { .. });
    let answer_the_rest = |cx: &mut TestAppContext| {
        for _ in 0..4 {
            fixture.stub.release(|q| !slow(q));
            fixture.frame(cx);
        }
    };
    answer_the_rest(cx);
    fixture.click(cx, "analyze-tab-byApp");
    answer_the_rest(cx);
    assert!(fixture.exists(cx, "analyze-app-usage"));
    assert_eq!(fixture.label(cx, "analyze-wpm-by-app-loading"), "Loading WPM by app…");
    fixture.stub.release(slow);
    fixture.frame(cx);
    assert!(fixture.exists(cx, "analyze-wpm-by-app"));
}

#[gpui_kit::test]
fn the_slowest_read_is_sent_after_the_others(cx: &mut TestAppContext) {
    let fixture = open_with(cx, Stub { hold: true.into(), ..Stub::default() });
    let slow = |q: &Query| matches!(q, Query::Backspaces { .. });
    for _ in 0..4 {
        fixture.stub.release(|_| true);
        fixture.frame(cx);
    }
    fixture.click(cx, "analyze-tab-wpm");
    assert_eq!(fixture.stub.asked(slow), 0);
    fixture.stub.release(|_| true);
    fixture.frame(cx);
    assert_eq!(fixture.stub.asked(slow), 1);
    assert!(fixture.exists(cx, "analyze-wpm-chart"));
}

/// A press outside an open list closes it and reaches what it was made on.
#[gpui_kit::test]
fn save_is_taken_at_once_beside_an_open_list(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-filter-chip");
    fixture.click(cx, "analyze-filter-app");
    assert!(fixture.exists(cx, "analyze-filter-app-option-none"));
    fixture.click(cx, "analyze-filter-modal-apply");
    assert!(!fixture.exists(cx, "analyze-filter-modal-apply"), "one press saves");
}

/// The goal's field holds five digits without scrolling the first one out of
/// sight: a click at its left puts the caret before that digit.
#[gpui_kit::test]
fn a_five_digit_goal_is_shown_whole(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, point, px};

    let fixture = open(cx);
    let id = "analyze-streak-goal-keystrokes";
    fixture.click(cx, id);
    fixture.with(cx, |window, cx| {
        window.press("secondary-a", cx);
        window.input("39000", cx);
    });
    fixture.frame(cx);
    let field = fixture.with(cx, |window, _| window.find(id).bounds());
    let position = point(field.left() + px(12.), field.center().y);
    fixture.with(cx, |window, cx| {
        let down = MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(down.to_platform_input(), cx);
        let up = MouseUpEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            click_count: 1,
        };
        window.dispatch_event(up.to_platform_input(), cx);
    });
    fixture.frame(cx);
    fixture.with(cx, |window, cx| window.input("1", cx));
    fixture.frame(cx);
    let typed = fixture.with(cx, |window, _| window.find(id).value().map(str::to_owned));
    assert_eq!(typed.as_deref(), Some("139000"));
}
