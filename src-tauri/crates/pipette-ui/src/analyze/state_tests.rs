// SPDX-License-Identifier: GPL-2.0-or-later

use pipette_analyze::filters::{AnalysisTab, DeviceScope, WpmViewMode};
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
    assert_eq!(shown(&state), "snapshot minutes backspaces peaks");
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
