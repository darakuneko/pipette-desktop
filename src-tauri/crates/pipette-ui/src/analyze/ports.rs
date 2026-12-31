// SPDX-License-Identifier: GPL-2.0-or-later
//! What the screen is given: the data it reads ([`AnalyzeServices`]), where
//! its settings go ([`AnalyzeSettings`]) and the local clock.

use crate::state::hub::analyze::AnalyzePost;
use crate::state::hub::replace::HubLink;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use pipette_analyze::bigram::BigramEntry;
use pipette_analyze::ergonomics::HeatmapByCell;
use pipette_analyze::filters::DeviceScope;
use pipette_analyze::labels::DeviceInfos;
use pipette_analyze::layout_comparison::TargetResult;
use pipette_analyze::snapshot::KeymapSnapshot;
use pipette_js_json::Value;
use pipette_session::{AnalyzeUpdate, Clock};
use pipette_stats::locale::Locale;
use pipette_stats::results::TypingTestResult;
use pipette_stats::{LocalZone, RangeMs};
use pipette_typing_analytics::bigram_aggregate::DurationTotal;
use pipette_typing_analytics_db::{
    BksMinuteRow, DailySummary, KeyboardSummary, LayerUsageRow, MatrixCellDailyRow, MatrixCellRow,
    MinuteStatsRow, NamedTotals, PeakRecords, RolloverMinuteRow, SessionRow, TypingTestRun,
};

/// What a service answers later.
pub type Answer<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// A range of whole milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Window {
    pub from_ms: i64,
    pub to_ms: i64,
}

impl From<RangeMs> for Window {
    fn from(range: RangeMs) -> Self {
        Self { from_ms: range.from_ms as i64, to_ms: range.to_ms as i64 }
    }
}

impl From<Window> for RangeMs {
    fn from(window: Window) -> Self {
        RangeMs::new(window.from_ms as f64, window.to_ms as f64)
    }
}

/// The app, typing test and run filters; empty lists do not filter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Filters {
    pub apps: Vec<String>,
    pub tests: Vec<String>,
    pub runs: Vec<String>,
}

/// The rows of one keyboard a query reads: of which devices, narrowed how.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Scope {
    pub uid: String,
    pub device: DeviceScope,
    pub filters: Filters,
}

/// One read. Equal queries have the same answer until the data changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Query {
    /// The keyboards with typing data.
    Keyboards,
    /// What the screen reads of a keyboard's settings file.
    Settings {
        uid: String,
    },
    /// This device and the others with data of the keyboard.
    Devices {
        uid: String,
    },
    /// When this device saved the keyboard's keymap, oldest first.
    Snapshots {
        uid: String,
    },
    /// The keymap in use in the window.
    Snapshot {
        uid: String,
        window: Window,
    },
    Apps {
        uid: String,
        device: DeviceScope,
        window: Window,
    },
    TypingTests {
        uid: String,
        device: DeviceScope,
        window: Window,
    },
    Runs {
        uid: String,
        device: DeviceScope,
        window: Window,
        tests: Vec<String>,
    },
    /// Totals of every local day.
    Daily {
        scope: Scope,
    },
    Minutes {
        scope: Scope,
        window: Window,
    },
    Backspaces {
        scope: Scope,
        window: Window,
    },
    Peaks {
        scope: Scope,
        window: Window,
    },
    /// The most frequent key pairs or triples, `limit` at most.
    Bigrams {
        scope: Scope,
        window: Window,
        limit: u32,
        trigram: bool,
    },
    /// The keystrokes of each layer.
    LayerUsage {
        scope: Scope,
        window: Window,
    },
    /// The presses of each cell of each layer, day by day.
    MatrixDays {
        scope: Scope,
        window: Window,
    },
    /// The id and name of every stored key label layout.
    KeyLabels,
    /// The recorded presses of layer 0 placed on the layouts `source` and
    /// `target`, with the fingers assigned by `"row,col"`.
    Comparison {
        scope: Scope,
        window: Window,
        source: String,
        target: String,
        fingers: Vec<(String, String)>,
    },
    /// How many key pairs of each minute overlapped.
    Rollover {
        scope: Scope,
        window: Window,
    },
    /// How long each cell of each layer was held.
    DurationCells {
        scope: Scope,
        window: Window,
    },
    /// The presses of each cell of each layer.
    MatrixCells {
        scope: Scope,
        window: Window,
    },
    /// The presses of each cell of one layer.
    LayerHeat {
        scope: Scope,
        window: Window,
        layer: u32,
    },
    /// The typing sessions; the filters do not narrow them.
    Sessions {
        uid: String,
        device: DeviceScope,
        window: Window,
    },
    /// Each app's totals, with those of no single app.
    AppUsage {
        uid: String,
        device: DeviceScope,
        window: Window,
    },
    /// The totals of the minutes of one app each.
    WpmByApp {
        uid: String,
        device: DeviceScope,
        window: Window,
    },
}

/// The part of a keyboard's settings the screen reads, with what cannot be
/// read left out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoredSettings {
    pub analyze: Option<Value>,
    pub results: Vec<TypingTestResult>,
    /// The names given to the layers, by number.
    pub layer_names: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum Data {
    Keyboards(Vec<KeyboardSummary>),
    Settings(StoredSettings),
    Devices(DeviceInfos),
    Snapshots(Vec<f64>),
    Snapshot(Option<Box<KeymapSnapshot>>),
    /// App names or typing test labels.
    Names(Vec<String>),
    Runs(Vec<TypingTestRun>),
    Daily(Vec<DailySummary>),
    Minutes(Vec<MinuteStatsRow>),
    Backspaces(Vec<BksMinuteRow>),
    Peaks(PeakRecords),
    /// The pairs, and whether there are more than were asked for.
    Bigrams {
        entries: Vec<BigramEntry>,
        truncated: bool,
    },
    LayerUsage(Vec<LayerUsageRow>),
    MatrixDays(Vec<MatrixCellDailyRow>),
    KeyLabels(Vec<(String, String)>),
    /// The source, then the target; empty without a keymap snapshot or one
    /// of the layouts.
    Comparison(Vec<TargetResult>),
    Rollover(Vec<RolloverMinuteRow>),
    DurationCells(Vec<DurationTotal>),
    MatrixCells(Vec<MatrixCellRow>),
    LayerHeat(HeatmapByCell),
    Sessions(Vec<SessionRow>),
    /// Totals by app.
    Totals(Vec<NamedTotals>),
}

/// The reads and the sync, which run off the window's thread.
pub trait AnalyzeServices: Send + Sync {
    /// Dropping the answer may drop a read that has not started.
    fn query(&self, query: Query) -> Answer<Result<Data, String>>;

    /// Pulls and pushes the keyboard's typing data; whether all of it synced.
    fn sync(&self, uid: String) -> Answer<bool>;
}

pub trait AnalyzeSettings: Send + Sync {
    /// Changes the `analyze` field of the keyboard's settings. It is not
    /// waited for.
    fn change(&self, uid: &str, update: AnalyzeUpdate);
}

/// A saved search condition, as listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedCondition {
    pub id: String,
    pub label: String,
    /// The conditions it holds, in words; empty when none were written.
    pub summary: String,
    pub saved_at: String,
    /// Its post on the Hub.
    pub link: Option<HubLink>,
}

/// What the page asks of the Hub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubRequest {
    /// A new post of the condition `id`, or with `current` the update of the
    /// one it links.
    Publish {
        uid: String,
        id: String,
        post: Box<AnalyzePost>,
        current: Option<HubLink>,
    },
    Remove {
        uid: String,
        id: String,
    },
    /// A condition that linked `link` was deleted.
    Deleted {
        uid: String,
        link: HubLink,
    },
}

/// Why a saved condition could not be read or written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConditionError {
    /// The keyboard holds as many as it may.
    Full,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConditionChange {
    /// A new condition, or one in the place of `replace`, which keeps its Hub
    /// link.
    Save {
        json: String,
        label: String,
        summary: String,
        replace: Option<String>,
    },
    Rename {
        id: String,
        label: String,
    },
    Delete {
        id: String,
    },
}

/// The saved search conditions of each keyboard.
pub trait SavedConditions: Send + Sync {
    /// Newest first.
    fn list(&self, uid: String) -> Answer<Result<Vec<SavedCondition>, ConditionError>>;

    /// The stored text of the condition `id`.
    fn load(&self, uid: String, id: String) -> Answer<Result<String, ConditionError>>;

    fn change(&self, uid: String, change: ConditionChange) -> Answer<Result<(), ConditionError>>;
}

#[derive(Clone)]
pub struct AnalyzePorts {
    pub services: Arc<dyn AnalyzeServices>,
    pub settings: Arc<dyn AnalyzeSettings>,
    pub conditions: Arc<dyn SavedConditions>,
    pub clock: Arc<dyn Clock>,
    pub zone: LocalZone,
    /// How numbers are grouped, the system's.
    pub locale: Locale,
}
