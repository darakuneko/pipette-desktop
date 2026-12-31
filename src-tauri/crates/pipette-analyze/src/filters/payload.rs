// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved search condition of the filter store panel: tab, range and
//! filters.

use pipette_js_json::{Value, parse, stringify_with_gap};
use pipette_stats::RangeMs;

use super::state::device_scopes_from_value;
use super::write_back::overlay;
use super::*;

/// The furthest time from the epoch a JavaScript `Date` holds.
const MAX_TIME_MS: f64 = 8.64e15;

/// The most entries a keyboard keeps.
pub const ANALYZE_FILTER_STORE_MAX_ENTRIES_PER_KEYBOARD: u32 = 50;
/// The store's error text for a full keyboard.
pub const ANALYZE_FILTER_STORE_ERROR_MAX_ENTRIES: &str = "max entries reached";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadError {
    /// Not JSON, or not a condition.
    Unreadable,
    /// A condition of a version this build does not read.
    UnsupportedVersion,
}

impl PayloadError {
    pub fn key(self) -> &'static str {
        match self {
            Self::Unreadable => "analyzeFilterStore.loadFailed",
            Self::UnsupportedVersion => "analyzeFilterStore.unsupportedVersion",
        }
    }
}

/// A read condition. `filters` keeps the stored object, so that applying it
/// changes only what it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct FilterSnapshotPayload {
    pub analysis_tab: String,
    pub range: RangeMs,
    pub filters: Value,
}

/// The stored text of a condition. `previous` is the text the condition
/// holds now, when it is overwritten: what this version does not read stays,
/// as [`AnalyzeFilters::write_back`] says. A text that is not a condition of
/// this version is replaced whole.
pub fn filter_snapshot_json(
    tab: AnalysisTab,
    range: RangeMs,
    filters: &AnalyzeFilters,
    previous: Option<&str>,
    current_month: &str,
) -> String {
    let mut payload = previous
        .and_then(|text| parse(text).ok())
        .and_then(|value| value.as_object().cloned())
        .filter(|o| o.get("version") == Some(&Value::Number(1.0)))
        .unwrap_or_default();
    let mut bounds = payload.get("range").and_then(Value::as_object).cloned().unwrap_or_default();
    bounds.insert("fromMs", Value::Number(range.from_ms));
    bounds.insert("toMs", Value::Number(range.to_ms));
    let stored = payload.get("filters");
    let written = match stored {
        Some(stored) => {
            let restored = AnalyzeFilters::restore(Some(stored), current_month).to_value();
            overlay(Some(stored), &restored, &filters.to_value())
        }
        None => None,
    };
    let written = written.unwrap_or_else(|| filters.to_value());
    payload.insert("version", Value::Number(1.0));
    payload.insert("analysisTab", Value::from(tab.as_str()));
    payload.insert("range", bounds.into());
    payload.insert("filters", written);
    stringify_with_gap(&payload.into(), "  ")
}

pub fn parse_filter_snapshot(text: &str) -> Result<FilterSnapshotPayload, PayloadError> {
    let value = parse(text).map_err(|_| PayloadError::Unreadable)?;
    let Some(o) = value.as_object() else { return Err(PayloadError::Unreadable) };
    let tab = o.get("analysisTab").and_then(Value::as_str);
    let range = o.get("range").filter(|v| matches!(v, Value::Object(_) | Value::Array(_)));
    let filters = o.get("filters").filter(|v| matches!(v, Value::Object(_) | Value::Array(_)));
    match (o.get("version"), tab, range, filters) {
        (Some(Value::Number(v)), Some(tab), Some(range), Some(filters)) if *v == 1.0 => {
            let bound = |key: &str| match range.as_object().and_then(|r| r.get(key)) {
                Some(Value::Number(n)) => *n,
                _ => f64::NAN,
            };
            let (from, to) = (bound("fromMs"), bound("toMs"));
            // Also false for NaN.
            let holds = |ms: f64| ms.abs() <= MAX_TIME_MS;
            if !holds(from) || !holds(to) {
                return Err(PayloadError::Unreadable);
            }
            Ok(FilterSnapshotPayload {
                analysis_tab: tab.to_owned(),
                range: RangeMs::new(from, to),
                filters: filters.clone(),
            })
        }
        _ => Err(if o.contains_key("version") {
            PayloadError::UnsupportedVersion
        } else {
            PayloadError::Unreadable
        }),
    }
}

/// The filters after loading a condition over `current`. The pane then shows
/// the Summary tab whatever tab the condition was saved on.
pub fn apply_filter_snapshot(current: &AnalyzeFilters, payload: &FilterSnapshotPayload) -> AnalyzeFilters {
    let mut out = current.clone();
    let Some(saved) = payload.filters.as_object() else { return out };
    out.device_scopes = device_scopes_from_value(saved.get("deviceScopes"));
    let names = |key: &str| match saved.get(key) {
        Some(Value::Array(items)) => {
            normalize_app_scopes(&items.iter().filter_map(Value::as_str).collect::<Vec<_>>())
        }
        _ => Vec::new(),
    };
    out.app_scopes = names("appScopes");
    out.typing_test_scopes = names("typingTestScopes");
    out.run_id_scopes = names("runIdScopes");
    out.filter_dimension = parse_filter_dimension(saved.get("filterDimension"));
    out.apply_tab_settings(saved);
    out
}

/// The line under a saved condition: device, app, keymap and period.
pub fn filter_snapshot_summary(device: &str, app: &str, keymap: &str, range: &str) -> String {
    [device, app, keymap, range].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(", ")
}
