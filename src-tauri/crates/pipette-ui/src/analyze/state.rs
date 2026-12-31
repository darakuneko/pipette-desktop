// SPDX-License-Identifier: GPL-2.0-or-later
//! What the screen shows: the keyboard, the tab, its filters and period, and
//! the queries the shown view needs.

use pipette_analyze::filters::{
    ActivityView, AnalysisTab, AnalyzeFilters, WpmViewMode, default_range, primary_device_scope,
    prune_stale_scopes,
};
use pipette_analyze::profile::profile_window;
use pipette_analyze::range::{clamp_range_to_boundaries, snapshot_boundaries};
use pipette_js_json::Value;
use pipette_stats::{LocalZone, RangeMs};

use super::ports::{Filters, Query, Scope};

/// The most key pairs the typing profile reads.
pub const PROFILE_BIGRAM_LIMIT: u32 = 5_000;

#[derive(Debug, Clone, PartialEq)]
pub struct PaneState {
    pub uid: Option<String>,
    pub tab: AnalysisTab,
    /// Restored once the keyboard's settings are read.
    pub filters: Option<AnalyzeFilters>,
    /// The shown period. It is not saved.
    pub range: RangeMs,
    /// The picked keymap snapshot, which limits the period.
    pub snapshot_saved_at: Option<f64>,
    /// Whether the period was set to the keyboard's latest keymap.
    auto_ranged: bool,
}

/// A range in whole milliseconds, as the queries take it.
pub fn whole(range: RangeMs) -> RangeMs {
    RangeMs::new(range.from_ms.floor(), range.to_ms.floor())
}

impl PaneState {
    pub fn new(now_ms: f64) -> Self {
        Self {
            uid: None,
            tab: AnalysisTab::Summary,
            filters: None,
            range: whole(default_range(now_ms)),
            snapshot_saved_at: None,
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
        self.auto_ranged = false;
    }

    /// Takes the filters of the keyboard's `analyze` settings.
    pub fn restore(&mut self, analyze: Option<&Value>, current_month: &str) {
        let saved = analyze.and_then(Value::as_object).and_then(|o| o.get("filters"));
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
                out.push(Query::Bigrams { scope, window: profile, limit: PROFILE_BIGRAM_LIMIT });
            }
            AnalysisTab::Wpm => {
                out.push(Query::Minutes { scope: scope.clone(), window });
                if filters.wpm.view_mode == WpmViewMode::TimeSeries {
                    out.push(Query::Backspaces { scope: scope.clone(), window });
                    out.push(Query::Peaks { scope, window });
                }
            }
            _ => {}
        }
        out
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
