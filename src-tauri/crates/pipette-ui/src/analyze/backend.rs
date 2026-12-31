// SPDX-License-Identifier: GPL-2.0-or-later
//! The ports over the app's services: reads of the typing analytics database
//! and of the keyboard's files, off the window's thread, with the narrowing
//! and rounding the query handlers apply.

use crate::state::PendingWrites;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use pipette_analyze::bigram::BigramEntry;
use pipette_analyze::ergonomics::heatmap_by_cell;
use pipette_analyze::filters::DeviceScope;
use pipette_analyze::labels::DeviceInfos;
use pipette_analyze::layout_comparison::{
    BUILTIN_QWERTY_LAYOUT_ID, LAYOUT_COMPARISON_PHASE_1_METRICS, comparison_targets,
};
use pipette_analyze::snapshot::KeymapSnapshot;
use pipette_entry_store::Entry;
use pipette_js_json::{JsString, Object, Value};
use pipette_keyboard_data::pipette_settings::parse_pipette_settings;
use pipette_keyboard_stores::{
    AnalyzeFilterError, StoreContext, delete_analyze_filter, get_key_label, list_analyze_filters,
    list_key_labels, load_analyze_filter, read_pipette_settings, rename_analyze_filter,
    replace_analyze_filter, save_analyze_filter,
};
use pipette_services::Services;
use pipette_session::{AnalyzeUpdate, SessionHandle, SettingsChange};
use pipette_stats::results::TypingTestResult;
use pipette_typing_analytics::TypingAnalytics;
use pipette_typing_analytics::bigram_aggregate::{
    aggregate_duration_totals, aggregate_pair_totals, rank_by_count,
};
use pipette_typing_analytics::identity::{os_platform, os_release};
use pipette_typing_analytics::keymap_snapshots::{
    get_keymap_snapshot_for_range, list_keymap_snapshot_summaries,
};
use pipette_typing_analytics::layout_comparison;
use pipette_typing_analytics_db::{AppAggregate, Gram, RemoteDeviceInfo, ScopeFilters, TypingAnalyticsDb};
use tokio::runtime::Handle;

use super::ports::{
    AnalyzeServices, AnalyzeSettings, Answer, ConditionChange, ConditionError, Data, Filters, Query,
    SavedCondition, SavedConditions, Scope, StoredSettings,
};
use crate::state::hub::favorites::link_of;

/// Pulls and pushes a keyboard's typing data.
pub type Sync = Arc<dyn Fn(String) -> Answer<bool> + Send + std::marker::Sync>;

const MINUTE_MS: f64 = 60_000.0;
/// `Number.MAX_SAFE_INTEGER`, the open end of a window.
const NO_END: f64 = 9_007_199_254_740_991.0;

#[derive(Clone)]
pub struct Backend {
    runtime: Handle,
    analytics: Arc<TypingAnalytics>,
    stores: StoreContext,
    sync: Option<Sync>,
    writes: PendingWrites,
}

impl Backend {
    /// `runtime` runs the reads and must be driven while the screen is used.
    pub fn new(
        runtime: Handle,
        analytics: Arc<TypingAnalytics>,
        stores: StoreContext,
        sync: Option<Sync>,
    ) -> Self {
        Self { runtime, analytics, stores, sync, writes: PendingWrites::default() }
    }

    /// Has the app's quit wait for what this writes.
    pub fn tracking(mut self, writes: PendingWrites) -> Self {
        self.writes = writes;
        self
    }

    /// The reads of `services`, with its typing data sync.
    pub fn of(services: &Arc<Services>, runtime: Handle) -> Self {
        let synced = Arc::clone(services);
        let sync: Sync = Arc::new(move |uid| {
            let services = Arc::clone(&synced);
            let task =
                synced.spawn(async move { services.analytics_sync.execute_analytics_sync(&uid).await });
            Box::pin(async move { task.await.unwrap_or(false) })
        });
        Self::new(runtime, Arc::clone(&services.analytics), services.stores.clone(), Some(sync))
    }
}

/// Settings writes through the session, which orders them with its own.
pub struct SessionSettings(pub SessionHandle);

impl AnalyzeSettings for SessionSettings {
    fn change(&self, uid: &str, update: AnalyzeUpdate) {
        // The write's outcome is logged by the session.
        drop(self.0.change_settings(uid, SettingsChange::Analyze(update)));
    }
}

/// Marks a read as no longer wanted when the answer is dropped.
struct Abandon(Arc<AtomicBool>);

impl Drop for Abandon {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn device_hash(device: &DeviceScope, own: &str) -> Option<String> {
    match device {
        DeviceScope::Own => Some(own.to_owned()),
        DeviceScope::All => None,
        DeviceScope::Hash(hash) => Some(hash.clone()),
    }
}

fn scope_filters(filters: &Filters) -> ScopeFilters {
    ScopeFilters {
        app_names: filters.apps.clone(),
        typing_tests: filters.tests.clone(),
        run_ids: filters.runs.clone(),
    }
}

/// The bounds of an Analyze window as the minute reads take them.
fn bounds(from_ms: i64, to_ms: i64) -> (f64, f64) {
    let since = (from_ms as f64).max(0.0);
    let until = to_ms as f64;
    (since, if until > since { until } else { NO_END })
}

/// A window widened to whole minutes, as the lists of names read it.
fn minutes(from_ms: i64, to_ms: i64) -> (f64, f64) {
    ((from_ms as f64 / MINUTE_MS).floor() * MINUTE_MS, (to_ms as f64 / MINUTE_MS).ceil() * MINUTE_MS)
}

/// The settings file of `uid`, without what cannot be read.
fn stored_settings(stores: &StoreContext, uid: &str) -> Result<StoredSettings, String> {
    let file = read_pipette_settings(stores, uid).map_err(|e| e.to_string())?;
    let Some(settings) = file.content.as_deref().and_then(parse_pipette_settings) else {
        return Ok(StoredSettings::default());
    };
    let readable = settings.readable();
    let field = |key| readable.as_object().and_then(|o| o.get(key));
    let results = match field("typingTestResults") {
        Some(Value::Array(items)) => items.iter().filter_map(TypingTestResult::from_value).collect(),
        _ => Vec::new(),
    };
    let layer_names = match field("layerNames") {
        Some(Value::Array(names)) => {
            names.iter().map(|name| name.as_str().unwrap_or_default().to_owned()).collect()
        }
        _ => Vec::new(),
    };
    Ok(StoredSettings { analyze: field("analyze").cloned(), results, layer_names })
}

/// The id and name of the stored key label layouts, in their order.
fn key_labels(stores: &StoreContext) -> Result<Vec<(String, String)>, String> {
    let entries = list_key_labels(stores, false).map_err(|e| e.to_string())?;
    let text = |entry: &Entry, key| entry.get(key).and_then(Value::as_str).map(str::to_owned);
    Ok(entries.iter().filter_map(|e| Some((text(e, "id")?, text(e, "name")?))).collect())
}

/// A layout the comparison reads: its id and what each key types under it.
/// The built-in one changes nothing; `None` for one that is not stored.
pub(crate) fn comparison_layout(stores: &StoreContext, id: &str) -> Option<Value> {
    let map = if id == BUILTIN_QWERTY_LAYOUT_ID {
        Value::Object(Object::new())
    } else {
        let label = get_key_label(stores, &JsString::from(id)).ok()?;
        label.get("data")?.as_object()?.get("map")?.clone()
    };
    Some(Value::Object([("id", Value::from(id)), ("map", map)].into_iter().collect()))
}

/// What a comparison reads from files before the counts.
struct Comparing {
    snapshot: Value,
    options: layout_comparison::Options,
}

fn comparing(
    stores: &StoreContext,
    user_data: &std::path::Path,
    own: &str,
    query: &Query,
) -> Result<Option<Comparing>, String> {
    let Query::Comparison { scope, window, source, target, fingers } = query else { return Ok(None) };
    let (from, to) = (window.from_ms as f64, window.to_ms as f64);
    let snapshot =
        get_keymap_snapshot_for_range(user_data, &scope.uid, own, from, to).map_err(|e| e.to_string())?;
    let layouts = comparison_layout(stores, source).zip(comparison_layout(stores, target));
    let Some((source, target)) = layouts.filter(|_| !matches!(snapshot, Value::Null)) else {
        return Ok(None);
    };
    let options = layout_comparison::Options {
        source: source.clone(),
        targets: vec![source, target],
        metrics: LAYOUT_COMPARISON_PHASE_1_METRICS.to_vec(),
        finger_overrides: Some(fingers.iter().cloned().collect()),
    };
    Ok(Some(Comparing { snapshot, options }))
}

/// Answers `query` from the database; `own` is this device's hash.
fn read(
    db: &TypingAnalyticsDb,
    own: &str,
    query: &Query,
) -> Result<Data, pipette_typing_analytics_db::Error> {
    let narrowed = |scope: &Scope| (device_hash(&scope.device, own), scope_filters(&scope.filters));
    Ok(match query {
        Query::Keyboards => Data::Keyboards(db.keyboards_with_typing_data()?),
        Query::Devices { uid } => {
            let this = RemoteDeviceInfo {
                machine_hash: own.to_owned(),
                os_platform: os_platform().to_owned(),
                os_release: os_release(),
            };
            Data::Devices(DeviceInfos { own: Some(this), remotes: db.remote_device_infos(uid, own)? })
        }
        Query::Apps { uid, device, window } | Query::TypingTests { uid, device, window } => {
            let kind = match query {
                Query::Apps { .. } => AppAggregate::Apps,
                _ => AppAggregate::TypingTests,
            };
            let (since, until) = minutes(window.from_ms, window.to_ms);
            let hash = device_hash(device, own);
            let rows = db.app_aggregate(kind, uid, hash.as_deref(), since, until)?;
            Data::Names(rows.into_iter().map(|row| row.name).collect())
        }
        Query::Runs { uid, device, window, tests } => {
            let (since, until) = minutes(window.from_ms, window.to_ms);
            let hash = device_hash(device, own);
            Data::Runs(db.typing_test_runs(uid, hash.as_deref(), since, until, tests)?)
        }
        Query::Daily { scope } => {
            let (hash, filters) = narrowed(scope);
            Data::Daily(db.daily_summaries(&scope.uid, hash.as_deref(), &filters)?)
        }
        Query::Minutes { scope, window } => {
            let (hash, filters) = narrowed(scope);
            let (since, until) = bounds(window.from_ms, window.to_ms);
            Data::Minutes(db.minute_stats_in_range(&scope.uid, hash.as_deref(), since, until, &filters)?)
        }
        Query::Backspaces { scope, window } => {
            let (hash, filters) = narrowed(scope);
            let (since, until) = bounds(window.from_ms, window.to_ms);
            Data::Backspaces(db.backspace_minutes(&scope.uid, hash.as_deref(), since, until, &filters)?)
        }
        Query::Peaks { scope, window } => {
            let (hash, filters) = narrowed(scope);
            let (since, until) = bounds(window.from_ms, window.to_ms);
            Data::Peaks(db.peak_records(&scope.uid, hash.as_deref(), since, until, &filters)?)
        }
        Query::Bigrams { scope, window, limit, trigram } => {
            let (hash, filters) = narrowed(scope);
            let (since, until) = (window.from_ms as f64, window.to_ms as f64);
            let gram = if *trigram { Gram::Trigram } else { Gram::Bigram };
            let rows =
                db.ngram_minutes_in_range(gram, &scope.uid, hash.as_deref(), since, until, &filters)?;
            let totals = aggregate_pair_totals(&rows);
            let truncated = totals.len() > *limit as usize;
            let entries = rank_by_count(&totals, f64::from(*limit));
            let entries = entries.iter().filter_map(BigramEntry::from_value).collect();
            Data::Bigrams { entries, truncated }
        }
        Query::LayerUsage { scope, window } => {
            let (hash, filters) = narrowed(scope);
            let (since, until) = bounds(window.from_ms, window.to_ms);
            Data::LayerUsage(db.layer_usage(&scope.uid, hash.as_deref(), since, until, &filters)?)
        }
        Query::MatrixDays { scope, window } => {
            let (hash, filters) = narrowed(scope);
            let (since, until) = bounds(window.from_ms, window.to_ms);
            Data::MatrixDays(db.matrix_cells_by_day(&scope.uid, hash.as_deref(), since, until, &filters)?)
        }
        Query::Rollover { scope, window } => {
            let (hash, filters) = narrowed(scope);
            let (since, until) = (window.from_ms as f64, window.to_ms as f64);
            Data::Rollover(db.rollover_minutes(&scope.uid, hash.as_deref(), since, until, &filters)?)
        }
        Query::DurationCells { scope, window } => {
            let (hash, filters) = narrowed(scope);
            let (since, until) = (window.from_ms as f64, window.to_ms as f64);
            let rows = db.matrix_duration_cells(&scope.uid, hash.as_deref(), since, until, &filters)?;
            Data::DurationCells(aggregate_duration_totals(&rows))
        }
        Query::MatrixCells { scope, window } => {
            let (hash, filters) = narrowed(scope);
            let (since, until) = bounds(window.from_ms, window.to_ms);
            Data::MatrixCells(db.matrix_cells(&scope.uid, hash.as_deref(), since, until, &filters)?)
        }
        Query::LayerHeat { scope, window, layer } => {
            let (hash, filters) = narrowed(scope);
            let (since, until) = minutes(window.from_ms, window.to_ms);
            let layer = f64::from(*layer);
            let rows =
                db.matrix_counts_in_range(&scope.uid, hash.as_deref(), layer, since, until, &filters)?;
            Data::LayerHeat(heatmap_by_cell(&rows))
        }
        Query::Sessions { uid, device, window } => {
            let (since, until) = bounds(window.from_ms, window.to_ms);
            let hash = device_hash(device, own);
            Data::Sessions(db.sessions_in_range(uid, hash.as_deref(), since, until)?)
        }
        Query::AppUsage { uid, device, window } | Query::WpmByApp { uid, device, window } => {
            let kind = match query {
                Query::AppUsage { .. } => AppAggregate::AppUsage,
                _ => AppAggregate::WpmByApp,
            };
            let (since, until) = minutes(window.from_ms, window.to_ms);
            let hash = device_hash(device, own);
            Data::Totals(db.app_aggregate(kind, uid, hash.as_deref(), since, until)?)
        }
        // Read from files, not from the database.
        Query::Settings { .. }
        | Query::Snapshots { .. }
        | Query::Snapshot { .. }
        | Query::KeyLabels
        | Query::Comparison { .. } => Data::Snapshot(None),
    })
}

/// The presses of layer 0 in the window placed on the layouts.
fn compare(db: &TypingAnalyticsDb, own: &str, query: &Query, comparing: &Comparing) -> Result<Data, String> {
    let Query::Comparison { scope, window, .. } = query else { return Ok(Data::Snapshot(None)) };
    let (hash, filters) = (device_hash(&scope.device, own), scope_filters(&scope.filters));
    let (since, until) = minutes(window.from_ms, window.to_ms);
    let counts = db
        .matrix_counts_in_range(&scope.uid, hash.as_deref(), 0.0, since, until, &filters)
        .map_err(|e| e.to_string())?;
    let result = layout_comparison::compute(&counts, &comparing.snapshot, &comparing.options)
        .map_err(|e| e.to_string())?;
    Ok(Data::Comparison(comparison_targets(&result)))
}

/// Answers a query about the keyboard's files; `own` is this device's hash.
fn read_files(
    stores: &StoreContext,
    user_data: &std::path::Path,
    own: &str,
    query: &Query,
) -> Option<Result<Data, String>> {
    Some(match query {
        Query::Settings { uid } => stored_settings(stores, uid).map(Data::Settings),
        Query::KeyLabels => key_labels(stores).map(Data::KeyLabels),
        Query::Snapshots { uid } => list_keymap_snapshot_summaries(user_data, uid, own)
            .map(|list| {
                let saved = list.iter().filter_map(|s| match s.as_object()?.get("savedAt")? {
                    Value::Number(at) => Some(*at),
                    _ => None,
                });
                Data::Snapshots(saved.collect())
            })
            .map_err(|e| e.to_string()),
        Query::Snapshot { uid, window } => {
            let (from, to) = (window.from_ms as f64, window.to_ms as f64);
            get_keymap_snapshot_for_range(user_data, uid, own, from, to)
                .map(|value| Data::Snapshot(KeymapSnapshot::from_value(&value).map(Box::new)))
                .map_err(|e| e.to_string())
        }
        _ => return None,
    })
}

impl Backend {
    /// Runs a read or a write of the store files off the window's thread. The
    /// quit waits for either.
    fn stored<T: Send + 'static>(
        &self,
        work: impl FnOnce(&StoreContext) -> Result<T, AnalyzeFilterError> + Send + 'static,
    ) -> Answer<Result<T, ConditionError>> {
        let stores = self.stores.clone();
        let writing = self.writes.begin();
        let task = self.runtime.spawn_blocking(move || {
            let _writing = writing;
            work(&stores).map_err(|err| {
                log::warn!("[analyze] a saved condition could not be read or written: {err}");
                match err {
                    AnalyzeFilterError::MaxEntries => ConditionError::Full,
                    _ => ConditionError::Failed,
                }
            })
        });
        Box::pin(async move { task.await.unwrap_or(Err(ConditionError::Failed)) })
    }
}

fn saved_condition(entry: &Entry) -> Option<SavedCondition> {
    let text = |key| entry.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let id = entry.get("id").and_then(Value::as_str)?.to_owned();
    let link = link_of(entry);
    Some(SavedCondition {
        id,
        label: text("label"),
        summary: text("summary"),
        saved_at: text("savedAt"),
        link,
    })
}

impl SavedConditions for Backend {
    fn list(&self, uid: String) -> Answer<Result<Vec<SavedCondition>, ConditionError>> {
        self.stored(move |stores| {
            Ok(list_analyze_filters(stores, &uid)?.iter().filter_map(saved_condition).collect())
        })
    }

    fn load(&self, uid: String, id: String) -> Answer<Result<String, ConditionError>> {
        self.stored(move |stores| load_analyze_filter(stores, &uid, &id))
    }

    fn change(&self, uid: String, change: ConditionChange) -> Answer<Result<(), ConditionError>> {
        self.stored(move |stores| match change {
            ConditionChange::Save { json, label, summary, replace } => match replace {
                Some(old) => {
                    replace_analyze_filter(stores, &uid, &old, &json, &label, Some(&summary)).map(drop)
                }
                None => save_analyze_filter(stores, &uid, &json, &label, Some(&summary)).map(drop),
            },
            ConditionChange::Rename { id, label } => rename_analyze_filter(stores, &uid, &id, &label),
            ConditionChange::Delete { id } => delete_analyze_filter(stores, &uid, &id),
        })
    }
}

impl AnalyzeServices for Backend {
    fn query(&self, query: Query) -> Answer<Result<Data, String>> {
        let abandoned = Arc::new(AtomicBool::new(false));
        let guard = Abandon(Arc::clone(&abandoned));
        let (analytics, stores) = (Arc::clone(&self.analytics), self.stores.clone());
        let task = self.runtime.spawn(async move {
            let ready = analytics.ready().await.map_err(|e| e.to_string())?;
            let own = ready.machine_hash.clone();
            let user_data = analytics.user_data().to_path_buf();
            if matches!(
                query,
                Query::Settings { .. } | Query::Snapshots { .. } | Query::Snapshot { .. } | Query::KeyLabels
            ) {
                let read = tokio::task::spawn_blocking(move || read_files(&stores, &user_data, &own, &query));
                return read.await.map_err(|e| e.to_string())?.unwrap_or(Ok(Data::Snapshot(None)));
            }
            // A comparison reads its keymap and layouts before the counts.
            let comparing = if matches!(query, Query::Comparison { .. }) {
                let (query, own) = (query.clone(), own.clone());
                let read = tokio::task::spawn_blocking(move || comparing(&stores, &user_data, &own, &query));
                match read.await.map_err(|e| e.to_string())?? {
                    Some(comparing) => Some(comparing),
                    None => return Ok(Data::Comparison(Vec::new())),
                }
            } else {
                None
            };
            let answer = ready.db.call(move |db| {
                if abandoned.load(Ordering::Relaxed) {
                    return Err("abandoned".to_owned());
                }
                match &comparing {
                    Some(comparing) => compare(db, &own, &query, comparing),
                    None => read(db, &own, &query).map_err(|e| e.to_string()),
                }
            });
            answer.await.map_err(|e| e.to_string())?
        });
        Box::pin(async move {
            let _guard = guard;
            task.await.map_err(|e| e.to_string())?
        })
    }

    fn sync(&self, uid: String) -> Answer<bool> {
        match &self.sync {
            Some(sync) => sync(uid),
            None => Box::pin(async { false }),
        }
    }
}
