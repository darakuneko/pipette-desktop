// SPDX-License-Identifier: GPL-2.0-or-later
//! The texts of the filter row: the summary chip, the multi-select buttons,
//! run names, and the loading overlay's phase.

use std::collections::HashMap;

use pipette_i18n::Catalog;
use pipette_stats::format::{format_date_time, format_date_time_ms};
use pipette_stats::results::TypingTestResult;
use pipette_stats::{LocalZone, RangeMs};
use pipette_typing_analytics_db::RemoteDeviceInfo;
use serde::Serialize;

use crate::EMPTY_STAT_VALUE;
use crate::filters::{DeviceScope, FilterDimension};
use crate::text::{tr, tr_with};

/// The characters of a machine hash shown.
const HASH_DISPLAY_LEN: usize = 8;

/// `platform - release (hash)`, without the release when it has none.
pub fn device_name(info: &RemoteDeviceInfo) -> String {
    let hash: String = info.machine_hash.chars().take(HASH_DISPLAY_LEN).collect();
    let platform = if info.os_platform.is_empty() { "?" } else { &info.os_platform };
    if info.os_release.is_empty() {
        format!("{platform} ({hash})")
    } else {
        format!("{platform} - {} ({hash})", info.os_release)
    }
}

/// This device and the others that synced typing data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceInfos {
    pub own: Option<RemoteDeviceInfo>,
    pub remotes: Vec<RemoteDeviceInfo>,
}

pub fn device_label(catalog: &Catalog, scope: &DeviceScope, devices: &DeviceInfos) -> String {
    let own = || tr(catalog, "analyze.filters.deviceOption.own");
    match scope {
        DeviceScope::All => tr(catalog, "analyze.filters.deviceOption.all"),
        DeviceScope::Hash(hash) => {
            devices.remotes.iter().find(|r| r.machine_hash == *hash).map_or_else(own, device_name)
        }
        DeviceScope::Own => devices.own.as_ref().map_or_else(own, device_name),
    }
}

/// `from - to`.
pub fn period_label(zone: &LocalZone, range: RangeMs) -> String {
    format!("{} - {}", format_date_time_ms(zone, range.from_ms), format_date_time_ms(zone, range.to_ms))
}

/// The text of a multi-select: nothing chosen, the one name, or the first and
/// how many more. `prefix` is `analyze.filters.appOption` and the like.
pub fn multi_select_label<S: AsRef<str>>(catalog: &Catalog, prefix: &str, labels: &[S]) -> String {
    match labels {
        [] => tr(catalog, &format!("{prefix}.none")),
        [only] => only.as_ref().to_owned(),
        [first, rest @ ..] => tr_with(
            catalog,
            &format!("{prefix}.multi"),
            [("first", first.as_ref().into()), ("rest", rest.len().into())],
        ),
    }
}

/// The selected values that are still offered; `None` when all are, or
/// nothing is offered yet.
pub fn prune_selection(options: &[&str], selected: &[String]) -> Option<Vec<String>> {
    if selected.is_empty() || options.is_empty() {
        return None;
    }
    let kept: Vec<String> = selected.iter().filter(|v| options.contains(&v.as_str())).cloned().collect();
    (kept.len() != selected.len()).then_some(kept)
}

/// The selection after clicking a value.
pub fn toggle_selection(selected: &[String], value: &str) -> Vec<String> {
    if selected.iter().any(|v| v == value) {
        selected.iter().filter(|v| *v != value).cloned().collect()
    } else {
        selected.iter().cloned().chain([value.to_owned()]).collect()
    }
}

/// History names by run id: the saved name, or the run's time.
pub fn run_label_map(zone: &LocalZone, results: &[TypingTestResult]) -> HashMap<String, String> {
    results
        .iter()
        .filter_map(|r| {
            let id = r.run_id.as_ref().filter(|id| !id.is_empty())?;
            let label = r.name.as_ref().filter(|n| !n.is_empty()).cloned();
            Some((id.clone(), label.unwrap_or_else(|| format_date_time(zone, &r.date))))
        })
        .collect()
}

/// A run's name from the history, else the time of its first minute, else
/// its id.
pub fn run_label(
    zone: &LocalZone,
    history: &HashMap<String, String>,
    first_ms: Option<f64>,
    run_id: &str,
) -> String {
    if let Some(label) = history.get(run_id) {
        return label.clone();
    }
    first_ms.map_or_else(|| run_id.to_owned(), |ms| format_date_time_ms(zone, ms))
}

/// The filter state the chip summarizes.
pub struct FilterConditionInput<'a> {
    pub keyboard_name: Option<&'a str>,
    pub device_scope: &'a DeviceScope,
    pub devices: &'a DeviceInfos,
    pub filter_dimension: FilterDimension,
    pub app_scopes: &'a [String],
    pub typing_test_scopes: &'a [String],
    /// The names of the filtered runs.
    pub run_labels: &'a [String],
    pub range: RangeMs,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterConditionLabels {
    pub keyboard_label: String,
    pub device_label: String,
    /// The apps, or the typing tests and their runs.
    pub source_label: String,
    pub period_label: String,
}

pub fn filter_condition_labels(
    catalog: &Catalog,
    zone: &LocalZone,
    input: &FilterConditionInput<'_>,
) -> FilterConditionLabels {
    let source_label = if input.filter_dimension == FilterDimension::TypingTest {
        let mut label =
            multi_select_label(catalog, "analyze.filters.typingTestOption", input.typing_test_scopes);
        if !input.typing_test_scopes.is_empty() && !input.run_labels.is_empty() {
            let runs = multi_select_label(catalog, "analyze.filters.runOption", input.run_labels);
            label = format!("{label} · {runs}");
        }
        label
    } else {
        multi_select_label(catalog, "analyze.filters.appOption", input.app_scopes)
    };
    FilterConditionLabels {
        keyboard_label: input.keyboard_name.unwrap_or(EMPTY_STAT_VALUE).to_owned(),
        device_label: device_label(catalog, input.device_scope, input.devices),
        source_label,
        period_label: period_label(zone, input.range),
    }
}

/// The keymap of the export's conditions: the current one, or its time.
pub fn keymap_condition_label(
    catalog: &Catalog,
    zone: &LocalZone,
    has_snapshot: bool,
    selected_saved_at: Option<f64>,
    saved_ats: &[f64],
) -> String {
    if !has_snapshot {
        return EMPTY_STAT_VALUE.to_owned();
    }
    let latest =
        saved_ats.iter().copied().fold(None, |max: Option<f64>, at| Some(max.map_or(at, |m| m.max(at))));
    match selected_saved_at {
        Some(at) if Some(at) != latest => format_date_time_ms(zone, at),
        _ => tr(catalog, "analyze.snapshotTimeline.current"),
    }
}

/// The apps of the export's conditions.
pub fn app_condition_label(catalog: &Catalog, app_scopes: &[String]) -> String {
    if app_scopes.is_empty() { tr(catalog, "analyze.filters.appOption.none") } else { app_scopes.join(", ") }
}

/// What the overlay over a pane waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadingPhase {
    Keyboards,
    Settings,
    Syncing,
    Snapshot,
    Preparing,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LoadingState {
    pub keyboards_loading: bool,
    pub filters_ready: bool,
    pub syncing: bool,
    pub snapshot_loading: bool,
    pub summaries_loading: bool,
    pub fingers_loading: bool,
    pub remote_hashes_loading: bool,
}

pub fn loading_phase(state: LoadingState) -> Option<LoadingPhase> {
    if state.keyboards_loading {
        Some(LoadingPhase::Keyboards)
    } else if !state.filters_ready {
        Some(LoadingPhase::Settings)
    } else if state.syncing {
        Some(LoadingPhase::Syncing)
    } else if state.snapshot_loading {
        Some(LoadingPhase::Snapshot)
    } else if state.summaries_loading || state.fingers_loading || state.remote_hashes_loading {
        Some(LoadingPhase::Preparing)
    } else {
        None
    }
}
