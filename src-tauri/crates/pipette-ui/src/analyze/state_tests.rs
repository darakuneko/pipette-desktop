// SPDX-License-Identifier: GPL-2.0-or-later

use pipette_analyze::filters::{
    ActivityMetric, ActivityView, AnalysisTab, AnalyzeFilters, DeviceScope, DistributionSection,
    ErgonomicsViewMode, HeatmapMode, IntervalViewMode, WpmViewMode,
};
use pipette_analyze::tapping_term::ConnectedTappingTerm;
use pipette_stats::{LocalZone, RangeMs};

use super::*;

const DAY: f64 = 86_400_000.0;
const NOW: f64 = 1_800_000_000_000.0;

fn ready() -> PaneState {
    let mut state = PaneState::new(NOW);
    state.select(Some("kb".to_owned()));
    state.restore(None, "2027-01");
    state
}

fn names(queries: &[Query]) -> Vec<&'static str> {
    queries
        .iter()
        .map(|q| match q {
            Query::Keyboards => "keyboards",
            Query::Settings { .. } => "settings",
            Query::Devices { .. } => "devices",
            Query::Snapshots { .. } => "snapshots",
            Query::Snapshot { .. } => "snapshot",
            Query::Apps { .. } => "apps",
            Query::TypingTests { .. } => "tests",
            Query::Runs { .. } => "runs",
            Query::Daily { .. } => "daily",
            Query::Minutes { .. } => "minutes",
            Query::Backspaces { .. } => "backspaces",
            Query::Peaks { .. } => "peaks",
            Query::Bigrams { .. } => "bigrams",
            Query::Rollover { .. } => "rollover",
            Query::DurationCells { .. } => "durations",
            Query::MatrixCells { .. } => "cells",
            Query::LayerHeat { .. } => "heat",
            Query::Sessions { .. } => "sessions",
            Query::AppUsage { .. } => "usage",
            Query::WpmByApp { .. } => "wpmByApp",
            Query::LayerUsage { .. } => "layerUsage",
            Query::MatrixDays { .. } => "days",
            Query::KeyLabels => "keyLabels",
            Query::Comparison { .. } => "comparison",
        })
        .collect()
}

#[test]
fn a_view_waits_for_the_filters_of_its_keyboard() {
    let zone = LocalZone::utc();
    let mut state = PaneState::new(NOW);
    assert_eq!(names(&state.queries(&zone, "2027-01-15")), ["keyboards"]);
    state.select(Some("kb".to_owned()));
    assert_eq!(names(&state.queries(&zone, "2027-01-15")), ["keyboards", "settings", "devices", "snapshots"]);
}

#[test]
fn each_tab_reads_what_it_draws() {
    let zone = LocalZone::utc();
    let mut state = ready();
    let shown = |state: &PaneState| names(&state.queries(&zone, "2027-01-15"))[4..].join(" ");
    assert_eq!(shown(&state), "snapshot daily minutes bigrams");
    state.tab = AnalysisTab::Wpm;
    assert_eq!(shown(&state), "snapshot minutes peaks backspaces");
    if let Some(filters) = &mut state.filters {
        filters.wpm.view_mode = WpmViewMode::TimeOfDay;
        filters.run_id_scopes = vec!["r".to_owned()];
        filters.filter_dimension = pipette_analyze::filters::FilterDimension::TypingTest;
        filters.typing_test_scopes = vec!["t".to_owned()];
    }
    assert_eq!(shown(&state), "snapshot runs minutes");
}

#[test]
fn the_period_starts_at_the_latest_keymap_once() {
    let mut state = ready();
    assert_eq!(state.range, RangeMs::new(NOW - 7. * DAY, NOW));
    state.take_snapshots(&[NOW - 30. * DAY, NOW - 20. * DAY], NOW);
    assert_eq!(state.range, RangeMs::new(NOW - 20. * DAY, NOW));
    assert_eq!(state.snapshot_saved_at, Some(NOW - 20. * DAY));
    state.range = RangeMs::new(NOW - 2. * DAY, NOW);
    state.take_snapshots(&[NOW - 30. * DAY, NOW - 20. * DAY], NOW);
    assert_eq!(state.range, RangeMs::new(NOW - 2. * DAY, NOW));
    state.snapshot_saved_at = Some(NOW - 30. * DAY);
    state.clamp(&[NOW - 30. * DAY, NOW - 20. * DAY], NOW);
    assert_eq!(state.range, RangeMs::new(NOW - 20. * DAY, NOW - 20. * DAY));
}

#[test]
fn a_device_that_is_gone_is_dropped() {
    let mut state = ready();
    assert!(!state.prune_devices(&[]));
    if let Some(filters) = &mut state.filters {
        filters.device_scopes = vec![DeviceScope::Hash("gone".to_owned())];
    }
    assert!(!state.prune_devices(&["gone"]));
    assert!(state.prune_devices(&["other"]));
    assert_eq!(state.scope().map(|s| s.device), Some(DeviceScope::Own));
}

#[test]
fn another_keyboard_starts_over() {
    let mut state = ready();
    state.take_snapshots(&[NOW - 30. * DAY], NOW);
    state.select(Some("other".to_owned()));
    assert_eq!((state.filters.is_some(), state.snapshot_saved_at), (false, None));
    state.take_snapshots(&[NOW - DAY], NOW);
    assert_eq!(state.snapshot_saved_at, Some(NOW - DAY));
}

#[test]
fn the_other_tabs_read_what_their_choices_need() {
    let zone = LocalZone::utc();
    let mut state = ready();
    let shown = |state: &PaneState| names(&state.queries(&zone, "2027-01-15"))[5..].join(" ");
    let mut read = |tab, choose: fn(&mut AnalyzeFilters)| {
        state.tab = tab;
        let mut filters = AnalyzeFilters::defaults("2027-01");
        choose(&mut filters);
        state.filters = Some(filters);
        shown(&state)
    };
    assert_eq!(read(AnalysisTab::Interval, |_| {}), "minutes peaks rollover");
    let distribution = |f: &mut AnalyzeFilters| f.interval.view_mode = IntervalViewMode::Distribution;
    assert_eq!(read(AnalysisTab::Interval, distribution), "minutes peaks");
    assert_eq!(
        read(AnalysisTab::Interval, |f| {
            f.interval.view_mode = IntervalViewMode::Distribution;
            f.interval.distribution_section = DistributionSection::Duration;
        }),
        "durations"
    );
    assert_eq!(read(AnalysisTab::Activity, |_| {}), "minutes");
    let sessions = |f: &mut AnalyzeFilters| f.activity.metric = ActivityMetric::Sessions;
    assert_eq!(read(AnalysisTab::Activity, sessions), "sessions");
    assert_eq!(read(AnalysisTab::Activity, |f| f.activity.view = ActivityView::Calendar), "daily");
    assert_eq!(
        read(AnalysisTab::Activity, |f| {
            f.activity.view = ActivityView::Calendar;
            f.activity.metric = ActivityMetric::Sessions;
        }),
        "daily sessions"
    );
    assert_eq!(read(AnalysisTab::ByApp, |_| {}), "usage wpmByApp");
    assert_eq!(read(AnalysisTab::KeyHeatmap, |f| f.heatmap.selected_layers = vec![0, 2]), "heat heat");
    assert_eq!(read(AnalysisTab::KeyHeatmap, |f| f.heatmap.mode = HeatmapMode::Speed), "bigrams");
    assert_eq!(read(AnalysisTab::KeyHeatmap, |f| f.heatmap.mode = HeatmapMode::Duration), "durations");
    assert_eq!(read(AnalysisTab::KeyHeatmap, |f| f.device_scopes = vec![DeviceScope::Hash("x".into())]), "");
}

#[test]
fn the_advisor_is_offered_with_tap_hold_keys_and_reads_once_connected() {
    let zone = LocalZone::utc();
    let mut state = ready();
    state.tab = AnalysisTab::Interval;
    if let Some(filters) = &mut state.filters {
        filters.interval.view_mode = IntervalViewMode::Distribution;
        filters.interval.distribution_section = DistributionSection::TappingTerm;
    }
    assert_eq!(state.section(), DistributionSection::Interval);
    state.tap_hold_keys = true;
    assert_eq!(state.section(), DistributionSection::TappingTerm);
    let shown = |state: &PaneState| names(&state.queries(&zone, "2027-01-15"))[5..].join(" ");
    assert_eq!(shown(&state), "");
    state.connected_term = Some(ConnectedTappingTerm { term_ms: 200., reported: true });
    assert_eq!(shown(&state), "durations cells");
}

/// What the shown tab reads beyond what every tab does.
fn of_the_tab(state: &PaneState) -> Vec<&'static str> {
    let zone = LocalZone::utc();
    let all = names(&state.queries(&zone, "2027-01-15"));
    all.into_iter().skip_while(|name| *name != "snapshot").skip(1).collect()
}

#[test]
fn the_tabs_over_the_keymap_read_once_it_is_known() {
    let mut state = ready();
    state.tab = AnalysisTab::Ergonomics;
    assert!(of_the_tab(&state).is_empty());
    state.layers = 2;
    assert_eq!(of_the_tab(&state), ["heat", "heat"]);
    state.filters.as_mut().expect("filters").ergonomics.view_mode = ErgonomicsViewMode::Learning;
    assert_eq!(of_the_tab(&state), ["days"]);
    state.tab = AnalysisTab::Layer;
    assert_eq!(of_the_tab(&state), ["layerUsage", "cells"]);
    state.layers = 0;
    assert_eq!(of_the_tab(&state), ["layerUsage"]);
}

#[test]
fn a_comparison_is_read_with_a_target_and_a_keymap() {
    let mut state = ready();
    state.tab = AnalysisTab::LayoutComparison;
    state.layers = 1;
    assert_eq!(of_the_tab(&state), ["keyLabels"]);
    let filters = state.filters.as_mut().expect("filters");
    filters.layout_comparison.target_layout_id = Some("colemak".to_owned());
    assert_eq!(of_the_tab(&state), ["keyLabels", "comparison"]);
    state.layers = 0;
    assert_eq!(of_the_tab(&state), ["keyLabels"]);
}
