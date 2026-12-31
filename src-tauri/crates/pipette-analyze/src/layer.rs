// SPDX-License-Identifier: GPL-2.0-or-later
//! The Layer tab: keystrokes per layer, or how often each layer was
//! activated by a layer key.

use indexmap::IndexMap;
use pipette_i18n::Catalog;
use pipette_keycodes::{LayerOpKind, get_layer_op_target};
use pipette_stats::locale::Locale;
use pipette_typing_analytics_db::{LayerUsageRow, MatrixCellRow};
use serde::Serialize;

use crate::chart::Tooltip;
use crate::ergonomics::count_tooltip;
use crate::filters::LayerViewMode;
use crate::snapshot::{KeymapSnapshot, MAX_SNAPSHOT_LAYERS};
use crate::text::tr_with;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerBar {
    pub layer: u32,
    /// `Layer 0 · Base` on one line, for the tooltip.
    pub label: String,
    /// The same on two lines, for the axis.
    pub axis_label: String,
    pub value: f64,
}

/// Counts by layer, in the order the layers first appear.
pub type LayerCounts = IndexMap<u32, f64>;

fn layer_number(layer: f64) -> Option<u32> {
    (layer.is_finite() && layer >= 0.0).then_some(layer as u32)
}

fn positive(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 { value } else { 0.0 }
}

pub fn aggregate_layer_keystrokes(rows: &[LayerUsageRow]) -> LayerCounts {
    let mut out = LayerCounts::new();
    for row in rows {
        let Some(layer) = layer_number(row.layer) else { continue };
        let add = positive(row.keystrokes);
        if add != 0.0 {
            *out.entry(layer).or_insert(0.0) += add;
        }
    }
    out
}

/// Layer keys pressed, by the layer they reach. A tap of a hold layer key
/// (`LT`, `LM`) sends its key and does not count.
pub fn aggregate_layer_activations(
    cells: &[MatrixCellRow],
    snapshot: &KeymapSnapshot,
    exclude_layer: Option<u32>,
) -> LayerCounts {
    let mut out = LayerCounts::new();
    for cell in cells {
        if layer_number(cell.layer).is_none() {
            continue;
        }
        let Some(qmk_id) = snapshot.qmk_id(cell.layer, cell.row, cell.col) else { continue };
        let Some(target) = get_layer_op_target(qmk_id) else { continue };
        let Ok(layer) = u32::try_from(target.layer) else { continue };
        if exclude_layer == Some(layer) {
            continue;
        }
        let add = positive(if target.kind == LayerOpKind::Hold { cell.hold } else { cell.count });
        if add != 0.0 {
            *out.entry(layer).or_insert(0.0) += add;
        }
    }
    out
}

/// One bar per layer from 0 to the keyboard's count, or the highest layer
/// seen, zero where there is none. Layers of [`MAX_SNAPSHOT_LAYERS`] and
/// above are left out. `fallback` names a layer without a name of its own.
pub fn build_layer_bars(
    counts: &LayerCounts,
    layer_count: usize,
    layer_names: &[String],
    fallback: impl Fn(u32) -> String,
    exclude_layer: Option<u32>,
) -> Vec<LayerBar> {
    let known = counts.keys().copied().filter(|&layer| (layer as usize) < MAX_SNAPSHOT_LAYERS);
    let observed = known.max().map_or(0, |m| m as usize + 1);
    (0..layer_count.min(MAX_SNAPSHOT_LAYERS).max(observed))
        .map(|i| i as u32)
        .filter(|&i| exclude_layer != Some(i))
        .map(|i| {
            let name = layer_names.get(i as usize).map(|n| n.trim()).filter(|n| !n.is_empty());
            let base = fallback(i);
            let (label, axis_label) = match name {
                Some(name) => (format!("{base} · {name}"), format!("{base}\n{name}")),
                None => (base.clone(), base),
            };
            LayerBar { layer: i, label, axis_label, value: counts.get(&i).copied().unwrap_or(0.0) }
        })
        .collect()
}

/// `Layer 0`.
pub fn layer_label(catalog: &Catalog, layer: u32) -> String {
    tr_with(catalog, "analyze.layer.layerLabel", [("layer", layer.into())])
}

/// What one Layer chart is drawn from.
pub struct LayerChartInput<'a> {
    pub view_mode: LayerViewMode,
    /// For the keystrokes view.
    pub rows: &'a [LayerUsageRow],
    /// For the activations view.
    pub cells: &'a [MatrixCellRow],
    pub snapshot: Option<&'a KeymapSnapshot>,
    pub layer_names: &'a [String],
    /// Left out of the activations view.
    pub base_layer: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayerChart {
    pub bars: Vec<LayerBar>,
    pub tooltips: Vec<Tooltip>,
    /// Set when there is nothing to draw: the key of the notice.
    pub empty_key: Option<&'static str>,
}

pub fn layer_chart(catalog: &Catalog, locale: Locale, input: &LayerChartInput<'_>) -> LayerChart {
    let activations = input.view_mode == LayerViewMode::Activations;
    let empty = |key| LayerChart { bars: Vec::new(), tooltips: Vec::new(), empty_key: Some(key) };
    if activations && input.snapshot.is_none() {
        return empty("analyze.layer.requiresSnapshot");
    }
    let exclude = activations.then_some(input.base_layer);
    let counts = match input.snapshot {
        Some(snapshot) if activations => aggregate_layer_activations(input.cells, snapshot, exclude),
        _ => aggregate_layer_keystrokes(input.rows),
    };
    let bars = build_layer_bars(
        &counts,
        input.snapshot.map_or(0, |s| s.layers),
        input.layer_names,
        |layer| layer_label(catalog, layer),
        exclude,
    );
    if bars.iter().fold(0.0, |sum, b| sum + b.value) == 0.0 {
        return empty(if activations { "analyze.layer.noActivations" } else { "analyze.layer.noData" });
    }
    let unit = if activations { "analyze.unit.activations" } else { "analyze.unit.keys" };
    let tooltips = bars.iter().map(|b| count_tooltip(catalog, locale, &b.label, b.value, unit)).collect();
    LayerChart { bars, tooltips, empty_key: None }
}

/// The height of the chart in pixels: a row per bar, at least 220.
pub fn layer_chart_height(bars: usize) -> f64 {
    (bars as f64 * 44.0 + 32.0).max(220.0)
}
