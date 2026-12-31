// SPDX-License-Identifier: GPL-2.0-or-later
//! What a view draws, computed from the queries' answers. [`build`] runs off
//! the window's thread; nothing of it runs again while the pointer moves.

use std::collections::BTreeSet;
use std::sync::Arc;

use pipette_analyze::filters::{AnalysisTab, WpmFilters};
use pipette_i18n::Catalog;
use pipette_keycodes::KeycodeTable;
use pipette_stats::locale::Locale;
use pipette_stats::{LocalZone, RangeMs};
use pipette_typing_analytics_db::{BksMinuteRow, DailySummary, MinuteStatsRow, PeakRecords};

use super::ports::{Data, StoredSettings};
use super::{summary, wpm};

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
}

/// The rows of an answer, empty without one.
macro_rules! rows_of {
    ($name:ident, $variant:ident, $row:ty) => {
        pub fn $name(&self) -> &[$row] {
            match self.$name.as_deref() {
                Some(Data::$variant(rows)) => rows,
                _ => &[],
            }
        }
    };
}

impl Rows {
    rows_of!(daily, Daily, DailySummary);
    rows_of!(minutes, Minutes, MinuteStatsRow);
    rows_of!(backspaces, Backspaces, BksMinuteRow);
    rows_of!(bigrams, Bigrams, pipette_analyze::bigram::BigramEntry);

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

    /// Whether both hold the same answers.
    pub fn same(&self, other: &Self) -> bool {
        let all = |r: &Self| {
            [&r.settings, &r.snapshot, &r.daily, &r.minutes, &r.backspaces, &r.peaks, &r.bigrams]
                .map(|data| data.as_ref().map(Arc::as_ptr))
        };
        all(self) == all(other)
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
    /// Whether the filters name apps.
    pub app_filtered: bool,
    pub typing_test_scopes: Vec<String>,
    pub run_id_scopes: Vec<String>,
    /// Whether a snapshot of this device applies to the shown devices.
    pub snapshot_applies: bool,
    /// The series switched off in a legend.
    pub hidden: BTreeSet<String>,
}

impl Input {
    /// Whether a view built from `self` is the one `other` would give.
    pub fn same(&self, other: &Self) -> bool {
        self.tab == other.tab
            && self.rows.same(&other.rows)
            && self.range == other.range
            && self.today == other.today
            && self.wpm == other.wpm
            && self.app_filtered == other.app_filtered
            && self.typing_test_scopes == other.typing_test_scopes
            && self.run_id_scopes == other.run_id_scopes
            && self.snapshot_applies == other.snapshot_applies
            && self.hidden == other.hidden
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

pub enum Model {
    Summary(Box<summary::SummaryModel>),
    Wpm(Box<wpm::WpmModel>),
    /// A tab without a view here.
    Pending,
}

pub fn build(input: &Input, format: &Format) -> Model {
    match input.tab {
        AnalysisTab::Summary => Model::Summary(Box::new(summary::build(input, format))),
        AnalysisTab::Wpm => Model::Wpm(Box::new(wpm::build(input, format))),
        _ => Model::Pending,
    }
}
