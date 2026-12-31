// SPDX-License-Identifier: GPL-2.0-or-later
//! What a pane derives from its filters and the data it has: the settings it
//! reads beside the filters, the default period, and the choices that depend
//! on the keyboard's snapshot and devices.

use pipette_js_json::Value;
use pipette_layout::ergonomics::FingerType;
use pipette_stats::RangeMs;

use indexmap::IndexMap;

use super::*;

/// The days a pane shows when it opens.
pub const DEFAULT_RANGE_DAYS: f64 = 7.0;

pub fn default_range(now_ms: f64) -> RangeMs {
    RangeMs::new(now_ms - pipette_stats::bucket::DAY_MS * DEFAULT_RANGE_DAYS, now_ms)
}

/// Finger assignment overrides by `"row,col"`.
pub type FingerAssignments = IndexMap<String, FingerType>;

/// The stored form of [`FingerAssignments`]; entries that name no finger are
/// left out.
pub fn finger_assignments_from_value(value: Option<&Value>) -> FingerAssignments {
    value
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .filter_map(|(pos, finger)| {
                    Some((pos.as_str()?.to_owned(), FingerType::from_name(finger.as_str()?)?))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The `analyze` settings a pane reads beside its filters.
#[derive(Debug, Clone, PartialEq)]
pub struct PanePrefs {
    pub finger_assignments: FingerAssignments,
    /// The population reference line; on unless switched off.
    pub show_benchmark: bool,
}

/// `analyze` of a settings file.
pub fn pane_prefs(analyze: Option<&Value>) -> PanePrefs {
    let o = analyze.and_then(Value::as_object);
    PanePrefs {
        finger_assignments: finger_assignments_from_value(o.and_then(|o| o.get("fingerAssignments"))),
        show_benchmark: !matches!(o.and_then(|o| o.get("showBenchmark")), Some(Value::Bool(false))),
    }
}

/// The sections the interval distribution offers: the tapping term advisor
/// needs a loaded snapshot with tap-hold keys.
pub fn available_distribution_sections(
    snapshot_loading: bool,
    has_tap_hold_keys: bool,
) -> Vec<DistributionSection> {
    DistributionSection::ALL
        .iter()
        .copied()
        .filter(|&s| s != DistributionSection::TappingTerm || (!snapshot_loading && has_tap_hold_keys))
        .collect()
}

/// The stored pick while it is offered, otherwise the interval section.
pub fn effective_distribution_section(
    picked: DistributionSection,
    available: &[DistributionSection],
) -> DistributionSection {
    if available.contains(&picked) { picked } else { DistributionSection::Interval }
}

/// The scopes without devices that are gone; call once the device list is
/// loaded. `None` when nothing is stale.
pub fn prune_stale_scopes(scopes: &[DeviceScope], remote_hashes: &[&str]) -> Option<Vec<DeviceScope>> {
    let kept: Vec<DeviceScope> = scopes
        .iter()
        .filter(|scope| match scope {
            DeviceScope::Hash(hash) => remote_hashes.contains(&hash.as_str()),
            _ => true,
        })
        .cloned()
        .collect();
    (kept.len() != scopes.len()).then(|| normalize_device_scopes(&kept))
}

/// Snapshots are of this device, so none applies when only another device is
/// shown.
pub fn snapshot_applies(scopes: &[DeviceScope]) -> bool {
    !scopes.iter().all(|s| matches!(s, DeviceScope::Hash(_)))
}
