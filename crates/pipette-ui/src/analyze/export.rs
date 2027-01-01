// SPDX-License-Identifier: GPL-2.0-or-later
//! The CSV files of an export (pickBuilders in analyze-export-helpers.ts):
//! what each category reads, and the file built from it.

use std::sync::Arc;

use indexmap::IndexMap;
use pipette_analyze::csv::{
    CsvBundleEntry, HeatmapCsvInput, LayerCsvInput, WpmCsvInput, build_activity_csv, build_bigrams_csv,
    build_by_app_csv, build_duration_distribution_csv, build_ergonomics_csv, build_heatmap_csv,
    build_interval_csv, build_layer_csv, build_layout_comparison_csv, build_summary_csv, build_wpm_csv,
};
use pipette_analyze::ergonomics::HeatmapByCell;
use pipette_analyze::export::{Category, CsvKind, file_prefix, picked_csv_kinds};
use pipette_analyze::filters::{
    ActivityMetric, AnalyzeFilters, FingerAssignments, IntervalViewMode, distribution_forces_own_device,
};
use pipette_analyze::layout_comparison::{BUILTIN_QWERTY_LAYOUT_ID, BUILTIN_QWERTY_LAYOUT_NAME};
use pipette_analyze::snapshot::{KeymapSnapshot, MAX_SNAPSHOT_LAYERS};
use pipette_entry_store::sanitize_filename;
use pipette_stats::{LocalZone, RangeMs};

use super::model::Format;
use super::ports::{AnalyzeServices, Data, Query, Scope, Window};
use super::state::fingers_of;

/// The most pairs an export holds.
const BIGRAM_LIMIT: u32 = 5_000;

/// The conditions of an export in words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conditions {
    pub device: String,
    pub app: String,
    pub keymap: String,
    pub range: String,
}

/// What is exported: the shown keyboard, period and filters.
#[derive(Clone)]
pub struct ExportContext {
    pub keyboard_name: String,
    /// The machine part of the file names: a machine's hash, or `all`.
    pub machine: String,
    pub range: RangeMs,
    /// The devices, apps and typing tests read.
    pub scope: Scope,
    pub filters: AnalyzeFilters,
    pub fingers: FingerAssignments,
    /// The answer holding the keymap in use; `None` without one.
    pub snapshot: Option<Arc<Data>>,
    pub conditions: Conditions,
}

impl ExportContext {
    pub fn keymap(&self) -> Option<&KeymapSnapshot> {
        match self.snapshot.as_deref() {
            Some(Data::Snapshot(snapshot)) => snapshot.as_deref(),
            _ => None,
        }
    }

    pub fn has_target(&self) -> bool {
        self.filters.layout_comparison.target_layout_id.is_some()
    }

    pub fn same(&self, other: &Self) -> bool {
        self.keyboard_name == other.keyboard_name
            && self.machine == other.machine
            && self.range == other.range
            && self.scope == other.scope
            && self.filters == other.filters
            && self.fingers == other.fingers
            && self.conditions == other.conditions
            && self.snapshot.as_ref().map(Arc::as_ptr) == other.snapshot.as_ref().map(Arc::as_ptr)
    }
}

/// A file of an export: its name and text.
pub struct ExportFile {
    pub name: String,
    pub content: String,
}

/// The answer to `query`; a read that fails leaves its part of a file empty.
async fn read(services: &dyn AnalyzeServices, query: Query) -> Option<Data> {
    match services.query(query).await {
        Ok(data) => Some(data),
        Err(err) => {
            log::warn!("[analyze] a read of the export failed: {err}");
            None
        }
    }
}

macro_rules! rows {
    ($services:expr, $query:expr, $variant:ident) => {
        match read($services, $query).await {
            Some(Data::$variant(rows)) => rows,
            _ => Default::default(),
        }
    };
}

/// The presses of `layers`.
async fn layer_cells(
    services: &dyn AnalyzeServices,
    scope: &Scope,
    window: Window,
    layers: impl IntoIterator<Item = u32>,
) -> IndexMap<u32, HeatmapByCell> {
    let mut out = IndexMap::new();
    for layer in layers {
        let cells = rows!(services, Query::LayerHeat { scope: scope.clone(), window, layer }, LayerHeat);
        out.insert(layer, cells);
    }
    out
}

async fn file(
    services: &dyn AnalyzeServices,
    ctx: &ExportContext,
    format: &Format,
    kind: CsvKind,
) -> Option<CsvBundleEntry> {
    let Format { catalog, zone, table, .. } = format;
    let filters = &ctx.filters;
    let scope = ctx.scope.clone();
    let window: Window = ctx.range.into();
    // The distributions are of this device, whose keymap they are read
    // against.
    let distribution = filters.interval.view_mode == IntervalViewMode::Distribution;
    let interval_scope = Scope {
        device: match distribution_forces_own_device(filters.interval.view_mode) {
            true => pipette_analyze::filters::DeviceScope::Own,
            false => scope.device.clone(),
        },
        ..scope.clone()
    };
    let (uid, device) = (scope.uid.clone(), scope.device.clone());
    let snapshot = ctx.keymap();
    Some(match kind {
        CsvKind::Summary => {
            let daily = rows!(services, Query::Daily { scope }, Daily);
            build_summary_csv(zone, &daily, ctx.range)
        }
        CsvKind::Heatmap => {
            let selected = filters.heatmap.selected_layers.iter().copied();
            let cells = layer_cells(services, &scope, window, selected).await;
            let durations = rows!(services, Query::DurationCells { scope, window }, DurationCells);
            let input = HeatmapCsvInput {
                layer_cells: &cells,
                duration_cells: &durations,
                snapshot: snapshot?,
                filters: &filters.heatmap,
                range: ctx.range,
            };
            build_heatmap_csv(catalog, table, &input)
        }
        CsvKind::Wpm => {
            let minutes = rows!(services, Query::Minutes { scope: scope.clone(), window }, Minutes);
            let backspaces = rows!(services, Query::Backspaces { scope, window }, Backspaces);
            let input = WpmCsvInput {
                rows: &minutes,
                bks_rows: &backspaces,
                range: ctx.range,
                granularity: filters.wpm.granularity,
                view_mode: filters.wpm.view_mode,
                min_active_ms: filters.wpm.min_active_ms,
            };
            build_wpm_csv(zone, &input)
        }
        CsvKind::Interval => {
            let minutes = rows!(services, Query::Minutes { scope: interval_scope, window }, Minutes);
            let mode = filters.interval.view_mode;
            build_interval_csv(zone, &minutes, ctx.range, filters.wpm.granularity, mode)
        }
        CsvKind::DurationDistribution => {
            debug_assert!(distribution);
            let scope = interval_scope;
            let cells = rows!(services, Query::DurationCells { scope, window }, DurationCells);
            build_duration_distribution_csv(&cells)
        }
        CsvKind::Activity => {
            let metric = filters.activity.metric;
            let (minutes, sessions) = if metric == ActivityMetric::Sessions {
                (Vec::new(), rows!(services, Query::Sessions { uid, device, window }, Sessions))
            } else {
                (rows!(services, Query::Minutes { scope, window }, Minutes), Vec::new())
            };
            let least = filters.wpm.min_active_ms;
            build_activity_csv(zone, &minutes, &sessions, ctx.range, metric, least)
        }
        CsvKind::Ergonomics => {
            let snapshot = snapshot?;
            let layers = 0..snapshot.layers.min(MAX_SNAPSHOT_LAYERS) as u32;
            let cells = layer_cells(services, &scope, window, layers).await;
            build_ergonomics_csv(catalog, &cells, snapshot, &ctx.fingers)
        }
        CsvKind::Layer => {
            let usage = rows!(services, Query::LayerUsage { scope: scope.clone(), window }, LayerUsage);
            let cells = rows!(services, Query::MatrixCells { scope, window }, MatrixCells);
            let layer_names = match read(services, Query::Settings { uid }).await {
                Some(Data::Settings(stored)) => stored.layer_names,
                _ => Vec::new(),
            };
            let input = LayerCsvInput {
                usage: &usage,
                cells: &cells,
                snapshot,
                layer_names: &layer_names,
                base_layer: filters.layer.base_layer,
            };
            build_layer_csv(catalog, &input)
        }
        CsvKind::ByApp => {
            let (of, from) = (uid.clone(), device.clone());
            let usage = rows!(services, Query::AppUsage { uid: of, device: from, window }, Totals);
            let speeds = rows!(services, Query::WpmByApp { uid, device, window }, Totals);
            build_by_app_csv(&usage, &speeds)
        }
        CsvKind::Bigrams => {
            let gram = filters.bigrams.gram;
            let trigram = gram == 3;
            let query = Query::Bigrams { scope, window, limit: BIGRAM_LIMIT, trigram };
            let entries = match read(services, query).await {
                Some(Data::Bigrams { entries, .. }) => entries,
                _ => Vec::new(),
            };
            build_bigrams_csv(table, &entries, gram, snapshot, &ctx.fingers)
        }
        CsvKind::LayoutComparison => {
            let chosen = &filters.layout_comparison;
            let target = chosen.target_layout_id.clone()?;
            let source = chosen.source_layout_id.clone();
            let fingers = fingers_of(&ctx.fingers);
            let query = Query::Comparison { scope, window, source, target, fingers };
            let targets = rows!(services, query, Comparison);
            let layouts = rows!(services, Query::KeyLabels, KeyLabels);
            let name_of = |id: &str| {
                let stored = layouts.iter().find(|(stored, _)| stored == id).map(|(_, name)| name.clone());
                stored.or_else(|| {
                    (id == BUILTIN_QWERTY_LAYOUT_ID).then(|| BUILTIN_QWERTY_LAYOUT_NAME.to_owned())
                })
            };
            build_layout_comparison_csv(catalog, &targets, name_of)
        }
    })
}

/// The files of the `picked` categories, in the dialog's order.
pub async fn files(
    services: Arc<dyn AnalyzeServices>,
    ctx: ExportContext,
    format: Format,
    zone: LocalZone,
    picked: Vec<Category>,
) -> Vec<ExportFile> {
    let has_snapshot = ctx.keymap().is_some();
    let view = ctx.filters.interval.view_mode;
    let kinds = picked_csv_kinds(&picked, has_snapshot, ctx.has_target(), view);
    let range = ctx.range;
    let prefix = file_prefix(&zone, &ctx.keyboard_name, &ctx.machine, range.from_ms, range.to_ms);
    let mut out = Vec::new();
    for kind in kinds {
        let Some(entry) = file(services.as_ref(), &ctx, &format, kind).await else { continue };
        let mut name = sanitize_filename(&format!("{prefix}_{}", entry.slug));
        if !name.to_lowercase().ends_with(".csv") {
            name.push_str(".csv");
        }
        out.push(ExportFile { name, content: entry.content });
    }
    out
}
