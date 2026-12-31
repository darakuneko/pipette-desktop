// SPDX-License-Identifier: GPL-2.0-or-later
//! What the screen shows: the keyboard, the tab, its filters and period, and
//! the queries the shown view needs.

use pipette_analyze::bigram::ALL_PAIRS_LIMIT;
use pipette_analyze::calendar::{CalendarWindow, calendar_window};
use pipette_analyze::filters::{
    ActivityMetric, ActivityView, AnalysisTab, AnalyzeFilters, DeviceScope, DistributionSection,
    ErgonomicsViewMode, FingerAssignments, HeatmapMode, IntervalViewMode, WpmViewMode,
    available_distribution_sections, default_range, effective_distribution_section, filter_settings_field,
    primary_device_scope, prune_stale_scopes, snapshot_applies,
};
use pipette_analyze::profile::profile_window;
use pipette_analyze::range::{clamp_range_to_boundaries, snapshot_boundaries};
use pipette_analyze::tapping_term::ConnectedTappingTerm;
use pipette_js_json::Value;
use pipette_stats::{LocalZone, RangeMs};

use super::ports::{Filters, Query, Scope, Window};

/// The most key pairs the typing profile reads.
pub const PROFILE_BIGRAM_LIMIT: u32 = 5_000;

#[derive(Debug, Clone, PartialEq)]
pub struct PaneState {
    /// Whether this is the second pane of the split view, which keeps filters
    /// of its own.
    pub second: bool,
    pub uid: Option<String>,
    pub tab: AnalysisTab,
    /// Restored once the keyboard's settings are read.
    pub filters: Option<AnalyzeFilters>,
    /// The shown period. It is not saved.
    pub range: RangeMs,
    /// The picked keymap snapshot, which limits the period.
    pub snapshot_saved_at: Option<f64>,
    /// Whether the keymap in use has tap-hold keys, which the tapping term
    /// advisor needs.
    pub tap_hold_keys: bool,
    /// The layers of the keymap in use; 0 without one.
    pub layers: u32,
    /// The assigned fingers by `"row,col"`, in the positions' order.
    pub fingers: Vec<(String, String)>,
    /// The TAPPING_TERM of the shown keyboard while it is connected.
    pub connected_term: Option<ConnectedTappingTerm>,
    /// Whether the period was set to the keyboard's latest keymap.
    auto_ranged: bool,
}

/// The assigned fingers as a comparison's query holds them: in the positions'
/// order, so that equal assignments give equal queries.
pub fn fingers_of(assigned: &FingerAssignments) -> Vec<(String, String)> {
    let mut fingers: Vec<(String, String)> =
        assigned.iter().map(|(pos, finger)| (pos.clone(), finger.as_str().to_owned())).collect();
    fingers.sort();
    fingers
}

/// A range in whole milliseconds, as the queries take it.
pub fn whole(range: RangeMs) -> RangeMs {
    RangeMs::new(range.from_ms.floor(), range.to_ms.floor())
}

impl PaneState {
    pub fn new(now_ms: f64) -> Self {
        Self {
            second: false,
            uid: None,
            tab: AnalysisTab::Summary,
            filters: None,
            range: whole(default_range(now_ms)),
            snapshot_saved_at: None,
            tap_hold_keys: false,
            layers: 0,
            fingers: Vec::new(),
            connected_term: None,
            auto_ranged: false,
        }
    }

    /// Shows the keyboard `uid`; its filters are read anew.
    pub fn select(&mut self, uid: Option<String>) {
        if self.uid == uid {
            return;
        }
        self.uid = uid;
        self.filters = None;
        self.snapshot_saved_at = None;
        self.tap_hold_keys = false;
        self.layers = 0;
        self.fingers = Vec::new();
        self.auto_ranged = false;
    }

    /// The field of `analyze` that holds this pane's filters.
    pub fn filters_field(&self) -> &'static str {
        filter_settings_field(self.second)
    }

    /// Takes the filters of the keyboard's `analyze` settings.
    pub fn restore(&mut self, analyze: Option<&Value>, current_month: &str) {
        let field = self.filters_field();
        let saved = analyze.and_then(Value::as_object).and_then(|o| o.get(field));
        self.filters = Some(AnalyzeFilters::restore(saved, current_month));
    }

    /// Takes the times of the keyboard's keymap snapshots: the first time,
    /// the period starts at the latest one.
    pub fn take_snapshots(&mut self, saved_ats: &[f64], now_ms: f64) {
        let latest =
            saved_ats.iter().copied().fold(None, |max: Option<f64>, at| Some(max.map_or(at, |m| m.max(at))));
        if let Some(latest) = latest
            && !self.auto_ranged
        {
            self.auto_ranged = true;
            self.snapshot_saved_at = Some(latest);
            self.range = whole(RangeMs::new(latest, now_ms));
        }
        self.clamp(saved_ats, now_ms);
    }

    /// Keeps the period within the picked snapshot's time, except on the
    /// calendar, which shows its own months.
    pub fn clamp(&mut self, saved_ats: &[f64], now_ms: f64) {
        let calendar = self.tab == AnalysisTab::Activity
            && self.filters.as_ref().is_some_and(|f| f.activity.view == ActivityView::Calendar);
        if calendar {
            return;
        }
        let bounds = snapshot_boundaries(self.snapshot_saved_at, saved_ats, now_ms);
        self.range = whole(clamp_range_to_boundaries(self.range, bounds));
    }

    /// Drops chosen devices that are gone; whether one was.
    pub fn prune_devices(&mut self, remote_hashes: &[&str]) -> bool {
        let Some(filters) = &mut self.filters else { return false };
        let Some(kept) = prune_stale_scopes(&filters.device_scopes, remote_hashes) else { return false };
        filters.device_scopes = kept;
        true
    }

    /// The rows the shown filters read, once they are known.
    pub fn scope(&self) -> Option<Scope> {
        let uid = self.uid.clone()?;
        let filters = self.filters.as_ref()?.effective(Some(self.tab));
        Some(Scope {
            uid,
            device: primary_device_scope(&filters.device_scopes),
            filters: Filters {
                apps: filters.app_scopes,
                tests: filters.typing_test_scopes,
                runs: filters.run_id_scopes,
            },
        })
    }

    /// The sections the interval distribution offers.
    pub fn sections(&self) -> Vec<DistributionSection> {
        available_distribution_sections(false, self.tap_hold_keys)
    }

    /// The shown section of the interval distribution.
    pub fn section(&self) -> DistributionSection {
        let picked = self.filters.as_ref().map(|f| f.interval.distribution_section).unwrap_or_default();
        effective_distribution_section(picked, &self.sections())
    }

    /// The months the activity calendar shows.
    pub fn calendar_window(&self, zone: &LocalZone, today: &str) -> Option<CalendarWindow> {
        let calendar = &self.filters.as_ref()?.activity.calendar;
        let now = zone.date_parse(&format!("{today}T00:00:00"));
        Some(calendar_window(zone, calendar.months_to_show, &calendar.end_month_iso, now))
    }

    fn interval_queries(&self, filters: &AnalyzeFilters, scope: Scope, window: Window, out: &mut Vec<Query>) {
        if filters.interval.view_mode == IntervalViewMode::TimeSeries {
            out.push(Query::Minutes { scope: scope.clone(), window });
            out.push(Query::Peaks { scope: scope.clone(), window });
            out.push(Query::Rollover { scope, window });
            return;
        }
        // The distributions are of this device, whose keymap they are read
        // against.
        let own = Scope { device: DeviceScope::Own, ..scope };
        match self.section() {
            DistributionSection::Interval => {
                out.push(Query::Minutes { scope: own.clone(), window });
                out.push(Query::Peaks { scope: own, window });
            }
            DistributionSection::Duration => out.push(Query::DurationCells { scope: own, window }),
            DistributionSection::TappingTerm if self.connected_term.is_some() => {
                out.push(Query::DurationCells { scope: own.clone(), window });
                out.push(Query::MatrixCells { scope: own, window });
            }
            DistributionSection::TappingTerm => {}
        }
    }

    /// Every query the screen needs as it is, `today` being the local date.
    pub fn queries(&self, zone: &LocalZone, today: &str) -> Vec<Query> {
        let mut out = vec![Query::Keyboards];
        let Some(uid) = self.uid.clone() else { return out };
        out.push(Query::Settings { uid: uid.clone() });
        out.push(Query::Devices { uid: uid.clone() });
        out.push(Query::Snapshots { uid: uid.clone() });
        let (Some(scope), Some(filters)) = (self.scope(), self.filters.as_ref()) else { return out };
        let window = self.range.into();
        out.push(Query::Snapshot { uid: uid.clone(), window });
        // The chip names the filtered runs.
        if !scope.filters.runs.is_empty() {
            let (device, tests) = (scope.device.clone(), scope.filters.tests.clone());
            out.push(Query::Runs { uid, device, window, tests });
        }
        match self.tab {
            AnalysisTab::Summary => {
                let profile = profile_window(zone, today).range.into();
                out.push(Query::Daily { scope: scope.clone() });
                out.push(Query::Minutes { scope: scope.clone(), window: profile });
                let limit = PROFILE_BIGRAM_LIMIT;
                out.push(Query::Bigrams { scope, window: profile, limit, trigram: false });
            }
            AnalysisTab::Wpm => {
                out.push(Query::Minutes { scope: scope.clone(), window });
                if filters.wpm.view_mode == WpmViewMode::TimeSeries {
                    out.push(Query::Peaks { scope: scope.clone(), window });
                    // The slowest to read, so asked for last.
                    out.push(Query::Backspaces { scope, window });
                }
            }
            AnalysisTab::Interval => self.interval_queries(filters, scope, window, &mut out),
            AnalysisTab::Activity => {
                let sessions = filters.activity.metric == ActivityMetric::Sessions;
                let (uid, device) = (scope.uid.clone(), scope.device.clone());
                if filters.activity.view == ActivityView::Calendar {
                    out.push(Query::Daily { scope });
                    if sessions {
                        let window = self
                            .calendar_window(zone, today)
                            .map(|w| Window { from_ms: w.from_ms as i64, to_ms: w.to_ms as i64 });
                        out.extend(window.map(|window| Query::Sessions { uid, device, window }));
                    }
                } else if sessions {
                    out.push(Query::Sessions { uid, device, window });
                } else {
                    out.push(Query::Minutes { scope, window });
                }
            }
            AnalysisTab::ByApp => {
                let (uid, device) = (scope.uid, scope.device);
                out.push(Query::AppUsage { uid: uid.clone(), device: device.clone(), window });
                out.push(Query::WpmByApp { uid, device, window });
            }
            AnalysisTab::KeyHeatmap if snapshot_applies(&filters.device_scopes) => {
                match filters.heatmap.mode {
                    HeatmapMode::Count => {
                        let layers = filters.heatmap.selected_layers.iter();
                        out.extend(layers.map(|&layer| Query::LayerHeat {
                            scope: scope.clone(),
                            window,
                            layer,
                        }));
                    }
                    HeatmapMode::Speed => {
                        let limit = ALL_PAIRS_LIMIT as u32;
                        out.push(Query::Bigrams { scope, window, limit, trigram: false });
                    }
                    HeatmapMode::Duration => out.push(Query::DurationCells { scope, window }),
                }
            }
            AnalysisTab::Ergonomics if self.keymap_applies(filters) => {
                if filters.ergonomics.view_mode == ErgonomicsViewMode::Learning {
                    out.push(Query::MatrixDays { scope, window });
                } else {
                    let layers = 0..self.layers;
                    let cells = layers.map(|layer| Query::LayerHeat { scope: scope.clone(), window, layer });
                    out.extend(cells);
                }
            }
            AnalysisTab::Bigrams => {
                let limit = ALL_PAIRS_LIMIT as u32;
                let trigram = filters.bigrams.gram == 3;
                out.push(Query::Bigrams { scope, window, limit, trigram });
            }
            AnalysisTab::Layer => {
                out.push(Query::LayerUsage { scope: scope.clone(), window });
                if self.keymap_applies(filters) {
                    out.push(Query::MatrixCells { scope, window });
                }
            }
            AnalysisTab::LayoutComparison => {
                out.push(Query::KeyLabels);
                let comparison = &filters.layout_comparison;
                if let Some(target) = comparison.target_layout_id.clone()
                    && self.keymap_applies(filters)
                {
                    let source = comparison.source_layout_id.clone();
                    let fingers = self.fingers.clone();
                    out.push(Query::Comparison { scope, window, source, target, fingers });
                }
            }
            _ => {}
        }
        out
    }

    /// Whether there is a keymap and the shown devices are those it is of.
    fn keymap_applies(&self, filters: &AnalyzeFilters) -> bool {
        self.layers > 0 && snapshot_applies(&filters.device_scopes)
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
