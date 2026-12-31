// SPDX-License-Identifier: GPL-2.0-or-later
//! What a view draws, computed from the queries' answers. [`build`] runs off
//! the window's thread; nothing of it runs again while the pointer moves.

use std::collections::BTreeSet;
use std::sync::Arc;

use pipette_analyze::chart::Axis;
use pipette_analyze::color::Theme;
use pipette_analyze::filters::{
    ActivityFilters, AnalysisTab, BigramFilters, DistributionSection, ErgonomicsFilters, HeatmapFilters,
    IntervalFilters, LayoutComparisonFilters, WpmFilters,
};
use pipette_analyze::layout_comparison::TargetResult;
use pipette_analyze::snapshot::KeymapSnapshot;
use pipette_analyze::tapping_term::ConnectedTappingTerm;
use pipette_i18n::Catalog;
use pipette_js_json::Value;
use pipette_keycodes::KeycodeTable;
use pipette_stats::format::format_bucket_axis_label;
use pipette_stats::locale::Locale;
use pipette_stats::{LocalZone, RangeMs};
use pipette_typing_analytics::bigram_aggregate::DurationTotal;
use pipette_typing_analytics_db::{
    BksMinuteRow, DailySummary, LayerUsageRow, MatrixCellDailyRow, MatrixCellRow, MinuteStatsRow,
    NamedTotals, PeakRecords, RolloverMinuteRow, SessionRow,
};

use super::bigrams::BigramSorts;
use super::chart::XAxis;
use super::ports::{Data, StoredSettings};
use super::{activity, bigrams, by_app, comparison, ergonomics, heatmap, interval, layer, summary, wpm};

/// The answers a view is built from, each as far as the view asks for it.
#[derive(Clone, Default)]
pub struct Rows {
    pub settings: Option<Arc<Data>>,
    pub snapshot: Option<Arc<Data>>,
    pub daily: Option<Arc<Data>>,
    pub minutes: Option<Arc<Data>>,
    pub backspaces: Option<Arc<Data>>,
    pub peaks: Option<Arc<Data>>,
    pub bigrams: Option<Arc<Data>>,
    pub rollover: Option<Arc<Data>>,
    pub durations: Option<Arc<Data>>,
    pub matrix: Option<Arc<Data>>,
    pub sessions: Option<Arc<Data>>,
    pub usage: Option<Arc<Data>>,
    pub wpm_by_app: Option<Arc<Data>>,
    pub layer_usage: Option<Arc<Data>>,
    pub matrix_days: Option<Arc<Data>>,
    pub key_labels: Option<Arc<Data>>,
    pub comparison: Option<Arc<Data>>,
    /// The counts of each selected layer.
    pub layers: Vec<(u32, Arc<Data>)>,
}

/// The rows of an answer, empty without one.
macro_rules! rows_of {
    ($name:ident, $field:ident, $variant:ident, $row:ty) => {
        pub fn $name(&self) -> &[$row] {
            match self.$field.as_deref() {
                Some(Data::$variant(rows)) => rows,
                _ => &[],
            }
        }
    };
}

impl Rows {
    rows_of!(daily, daily, Daily, DailySummary);
    rows_of!(minutes, minutes, Minutes, MinuteStatsRow);
    rows_of!(backspaces, backspaces, Backspaces, BksMinuteRow);
    rows_of!(rollover, rollover, Rollover, RolloverMinuteRow);
    rows_of!(durations, durations, DurationCells, DurationTotal);
    rows_of!(matrix, matrix, MatrixCells, MatrixCellRow);
    rows_of!(sessions, sessions, Sessions, SessionRow);
    rows_of!(usage, usage, Totals, NamedTotals);
    rows_of!(wpm_by_app, wpm_by_app, Totals, NamedTotals);
    rows_of!(layer_usage, layer_usage, LayerUsage, LayerUsageRow);
    rows_of!(matrix_days, matrix_days, MatrixDays, MatrixCellDailyRow);
    rows_of!(key_labels, key_labels, KeyLabels, (String, String));
    rows_of!(comparison, comparison, Comparison, TargetResult);

    pub fn bigrams(&self) -> &[pipette_analyze::bigram::BigramEntry] {
        match self.bigrams.as_deref() {
            Some(Data::Bigrams { entries, .. }) => entries,
            _ => &[],
        }
    }

    pub fn bigrams_truncated(&self) -> bool {
        matches!(self.bigrams.as_deref(), Some(Data::Bigrams { truncated: true, .. }))
    }

    pub fn peak_records(&self) -> Option<&PeakRecords> {
        match self.peaks.as_deref() {
            Some(Data::Peaks(peaks)) => Some(peaks),
            _ => None,
        }
    }

    pub fn stored(&self) -> Option<&StoredSettings> {
        match self.settings.as_deref() {
            Some(Data::Settings(stored)) => Some(stored),
            _ => None,
        }
    }

    pub fn keymap(&self) -> Option<&KeymapSnapshot> {
        match self.snapshot.as_deref() {
            Some(Data::Snapshot(snapshot)) => snapshot.as_deref(),
            _ => None,
        }
    }

    /// Whether both hold the same answers.
    pub fn same(&self, other: &Self) -> bool {
        let all = |r: &Self| {
            [
                &r.settings,
                &r.snapshot,
                &r.daily,
                &r.minutes,
                &r.backspaces,
                &r.peaks,
                &r.bigrams,
                &r.rollover,
                &r.durations,
                &r.matrix,
                &r.sessions,
                &r.usage,
                &r.wpm_by_app,
                &r.layer_usage,
                &r.matrix_days,
                &r.key_labels,
                &r.comparison,
            ]
            .map(|data| data.as_ref().map(Arc::as_ptr))
        };
        let layers = |r: &Self| r.layers.iter().map(|(l, d)| (*l, Arc::as_ptr(d))).collect::<Vec<_>>();
        all(self) == all(other) && layers(self) == layers(other)
    }
}

/// Everything a view is built from.
#[derive(Clone)]
pub struct Input {
    pub tab: AnalysisTab,
    pub rows: Rows,
    pub range: RangeMs,
    /// The local date.
    pub today: String,
    pub wpm: WpmFilters,
    pub interval: IntervalFilters,
    pub activity: ActivityFilters,
    pub heatmap: HeatmapFilters,
    pub ergonomics: ErgonomicsFilters,
    pub bigrams: BigramFilters,
    /// The orders picked in the Bigrams tables.
    pub sorts: BigramSorts,
    /// The layer the activations are counted from.
    pub base_layer: u32,
    pub layout_comparison: LayoutComparisonFilters,
    /// The shown section of the interval distribution.
    pub section: DistributionSection,
    pub connected_term: Option<ConnectedTappingTerm>,
    /// Whether the filters name apps.
    pub app_filtered: bool,
    pub typing_test_scopes: Vec<String>,
    pub run_id_scopes: Vec<String>,
    /// Whether a snapshot of this device applies to the shown devices.
    pub snapshot_applies: bool,
    /// The series switched off in a legend.
    pub hidden: BTreeSet<String>,
    /// Which theme the ramps are for.
    pub theme: Theme,
}

impl Input {
    /// Whether a view built from `self` is the one `other` would give.
    pub fn same(&self, other: &Self) -> bool {
        self.tab == other.tab
            && self.rows.same(&other.rows)
            && self.range == other.range
            && self.today == other.today
            && self.wpm == other.wpm
            && self.interval == other.interval
            && self.activity == other.activity
            && self.heatmap == other.heatmap
            && self.ergonomics == other.ergonomics
            && self.bigrams == other.bigrams
            && self.sorts == other.sorts
            && self.base_layer == other.base_layer
            && self.layout_comparison == other.layout_comparison
            && self.section == other.section
            && self.connected_term == other.connected_term
            && self.app_filtered == other.app_filtered
            && self.typing_test_scopes == other.typing_test_scopes
            && self.run_id_scopes == other.run_id_scopes
            && self.snapshot_applies == other.snapshot_applies
            && self.hidden == other.hidden
            && self.theme == other.theme
    }

    /// The `analyze` settings.
    pub fn analyze(&self) -> Option<&Value> {
        self.rows.stored().and_then(|s| s.analyze.as_ref())
    }

    /// The keymap the view reads keys from.
    pub fn keymap(&self) -> Option<&KeymapSnapshot> {
        self.rows.keymap().filter(|_| self.snapshot_applies)
    }
}

/// How texts and local times are written.
#[derive(Clone)]
pub struct Format {
    pub catalog: Catalog,
    pub zone: LocalZone,
    pub locale: Locale,
    pub table: Arc<KeycodeTable>,
}

/// The x axis of a trend over `range` in buckets of `bucket_ms`.
pub fn time_axis(zone: &LocalZone, range: RangeMs, bucket_ms: f64) -> XAxis {
    let axis = Axis::fixed(range.from_ms, range.to_ms);
    let ticks =
        axis.ticks.iter().map(|&at| (at, format_bucket_axis_label(zone, at, bucket_ms).into())).collect();
    XAxis::Values { axis, ticks }
}

pub enum Model {
    Summary(Box<summary::SummaryModel>),
    Wpm(Box<wpm::WpmModel>),
    Interval(Box<interval::IntervalModel>),
    Activity(Box<activity::ActivityModel>),
    ByApp(Box<by_app::ByAppModel>),
    Heatmap(Box<heatmap::HeatmapModel>),
    Ergonomics(Box<ergonomics::ErgonomicsModel>),
    Bigrams(Box<bigrams::BigramsModel>),
    Layer(Box<layer::LayerModel>),
    Comparison(Box<comparison::ComparisonModel>),
}

pub fn build(input: &Input, format: &Format) -> Model {
    match input.tab {
        AnalysisTab::Summary => Model::Summary(Box::new(summary::build(input, format))),
        AnalysisTab::Wpm => Model::Wpm(Box::new(wpm::build(input, format))),
        AnalysisTab::Interval => Model::Interval(Box::new(interval::build(input, format))),
        AnalysisTab::Activity => Model::Activity(Box::new(activity::build(input, format))),
        AnalysisTab::ByApp => Model::ByApp(Box::new(by_app::build(input, format))),
        AnalysisTab::KeyHeatmap => Model::Heatmap(Box::new(heatmap::build(input, format))),
        AnalysisTab::Ergonomics => Model::Ergonomics(Box::new(ergonomics::build(input, format))),
        AnalysisTab::Bigrams => Model::Bigrams(Box::new(bigrams::build(input, format))),
        AnalysisTab::Layer => Model::Layer(Box::new(layer::build(input, format))),
        AnalysisTab::LayoutComparison => Model::Comparison(Box::new(comparison::build(input, format))),
    }
}
