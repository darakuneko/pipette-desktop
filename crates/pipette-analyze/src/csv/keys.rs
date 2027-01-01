// SPDX-License-Identifier: GPL-2.0-or-later
//! The CSV of the heatmap ranking, layer, ergonomics and bigram categories.

use std::collections::HashMap;

use indexmap::IndexMap;
use pipette_i18n::Catalog;
use pipette_keycodes::KeycodeTable;
use pipette_stats::format::format_share_percent;
use pipette_stats::{RangeMs, js};
use pipette_typing_analytics::bigram_aggregate::DurationTotal;
use pipette_typing_analytics_db::{LayerUsageRow, MatrixCellRow};

use super::{CsvBundleEntry, entry, number, optional, text};
use crate::bigram::{
    BigramEntry, KeycodeFingers, build_keycode_finger_map, classify_bigram, classify_word_position,
    parse_bigram_id, resolve_pair_fingers,
};
use crate::ergonomics::{HeatmapByCell, ROW_ORDER, aggregate_ergonomics, merge_layer_heatmaps};
use crate::filters::{FingerAssignments, HeatmapFilters};
use crate::heatmap::{
    LayerCells, LayerKeycodes, RankingInput, build_group_rankings, build_layer_keycodes, cell_key,
};
use crate::layer::{aggregate_layer_activations, aggregate_layer_keystrokes, build_layer_bars, layer_label};
use crate::snapshot::KeymapSnapshot;
use crate::text::{tr, tr_with};

pub struct HeatmapCsvInput<'a> {
    /// The presses of each selected layer.
    pub layer_cells: &'a LayerCells,
    pub duration_cells: &'a [DurationTotal],
    pub snapshot: &'a KeymapSnapshot,
    pub filters: &'a HeatmapFilters,
    pub range: RangeMs,
}

/// The count rankings, each row with the average duration of its cells,
/// whatever the chart's mode.
pub fn build_heatmap_csv(
    catalog: &Catalog,
    table: &KeycodeTable,
    input: &HeatmapCsvInput<'_>,
) -> CsvBundleEntry {
    let filters = input.filters;
    let durations: HashMap<String, &DurationTotal> = input
        .duration_cells
        .iter()
        .map(|c| (cell_key(c.layer, &pipette_layout::pos_key(c.row, c.col)), c))
        .collect();
    let keycodes: IndexMap<u32, LayerKeycodes> = filters
        .selected_layers
        .iter()
        .map(|&layer| (layer, build_layer_keycodes(table, input.snapshot, layer)))
        .collect();
    let positions = input.snapshot.layout.as_ref().map(|l| l.positions()).unwrap_or_default();
    let ranking = RankingInput {
        layer_cells: input.layer_cells,
        layer_keycodes: &keycodes,
        positions: &positions,
        range: input.range,
        normalization: filters.normalization,
        aggregate_mode: filters.aggregate_mode,
        key_group_filter: filters.key_group_filter,
        limit: filters.frequent_used_n,
    };
    let mut rows = Vec::new();
    for (group_index, group) in filters.groups.iter().enumerate() {
        let label = match group.as_slice() {
            [only] => tr_with(catalog, "analyze.keyHeatmap.layerOption", [("i", (*only).into())]),
            _ => {
                let layers = group.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
                tr_with(catalog, "analyze.keyHeatmap.layerOptionMulti", [("layers", layers.into())])
            }
        };
        for (rank, e) in build_group_rankings(table, group, &ranking).iter().enumerate() {
            let (mut samples, mut sum) = (0.0, 0.0);
            for (&layer, positions) in &e.cells_by_layer {
                for pos in positions {
                    let Some(cell) = durations.get(&cell_key(f64::from(layer), pos)) else { continue };
                    samples += cell.count;
                    sum += cell.sum;
                }
            }
            let average = (samples > 0.0).then(|| js::round(sum / samples));
            rows.push(vec![
                number(group_index as f64),
                text(&label),
                number((rank + 1) as f64),
                text(&e.key_label),
                text(&e.layer_label),
                text(&e.matrix_label),
                number(e.count),
                optional(average),
                optional((samples != 0.0).then_some(samples)),
            ]);
        }
    }
    entry(
        "analyze-heatmap-ranking",
        &[
            "group_idx",
            "group_label",
            "rank",
            "key_label",
            "layer_label",
            "matrix_label",
            "count",
            "avg_duration_ms",
            "duration_samples",
        ],
        &rows,
    )
}

pub struct LayerCsvInput<'a> {
    pub usage: &'a [LayerUsageRow],
    pub cells: &'a [MatrixCellRow],
    pub snapshot: Option<&'a KeymapSnapshot>,
    pub layer_names: &'a [String],
    pub base_layer: u32,
}

/// The keystrokes of every layer and, with a snapshot, the activations.
pub fn build_layer_csv(catalog: &Catalog, input: &LayerCsvInput<'_>) -> CsvBundleEntry {
    let layers = input.snapshot.map_or(0, |s| s.layers);
    let fallback = |layer| layer_label(catalog, layer);
    let keystrokes =
        build_layer_bars(&aggregate_layer_keystrokes(input.usage), layers, input.layer_names, fallback, None);
    let activations = input.snapshot.map_or_else(Vec::new, |snapshot| {
        let base = Some(input.base_layer);
        let counts = aggregate_layer_activations(input.cells, snapshot, base);
        build_layer_bars(&counts, layers, input.layer_names, fallback, base)
    });
    let rows: Vec<_> = keystrokes
        .iter()
        .map(|b| ("keystrokes", b))
        .chain(activations.iter().map(|b| ("activations", b)))
        .map(|(view, b)| vec![text(view), number(f64::from(b.layer)), text(&b.label), number(b.value)])
        .collect();
    entry("analyze-layer", &["view", "layer", "layer_label", "count"], &rows)
}

/// `layer_cells` are the presses of every layer of the snapshot.
pub fn build_ergonomics_csv(
    catalog: &Catalog,
    layer_cells: &IndexMap<u32, HeatmapByCell>,
    snapshot: &KeymapSnapshot,
    overrides: &FingerAssignments,
) -> CsvBundleEntry {
    let merged = merge_layer_heatmaps(layer_cells);
    let aggregation = aggregate_ergonomics(&merged, snapshot.keys(), Some(overrides));
    let row = |metric: &str, id: &str, key: &str, value: f64| {
        vec![text(metric), text(id), text(&tr(catalog, key)), number(value)]
    };
    let mut rows = Vec::new();
    for finger in pipette_layout::ergonomics::FINGER_LIST {
        let id = finger.as_str();
        let key = format!("analyze.ergonomics.finger.{id}");
        rows.push(row("finger", id, &key, aggregation.finger.get(finger)));
    }
    rows.push(row("hand", "left", "analyze.ergonomics.hand.left", aggregation.hand.left));
    rows.push(row("hand", "right", "analyze.ergonomics.hand.right", aggregation.hand.right));
    for category in ROW_ORDER {
        let id = category.as_str();
        let key = format!("analyze.ergonomics.rowCategory.{id}");
        rows.push(row("row", id, &key, aggregation.row.get(category)));
    }
    entry("analyze-ergonomics", &["metric", "id", "label", "value"], &rows)
}

/// The pairs or triples (`gram` 2 or 3) with their class and word position,
/// which only pairs have; the class also needs a snapshot.
pub fn build_bigrams_csv(
    table: &KeycodeTable,
    entries: &[BigramEntry],
    gram: u8,
    snapshot: Option<&KeymapSnapshot>,
    overrides: &FingerAssignments,
) -> CsvBundleEntry {
    let mut fingers = KeycodeFingers::new();
    if gram == 2
        && let Some(snapshot) = snapshot
        && let Some(layout) = snapshot.layout.as_ref().filter(|l| !l.keys.is_empty())
    {
        fingers = build_keycode_finger_map(table, snapshot, layout, Some(overrides), snapshot.vial_protocol);
    }
    let protocol = snapshot.and_then(|s| s.vial_protocol);
    let recorded = table.with_protocol(protocol);
    let classify = gram == 2 && snapshot.is_some();
    let rows: Vec<_> = entries
        .iter()
        .map(|e| {
            let class = if classify {
                let pair = resolve_pair_fingers(&e.ngram_id, &fingers);
                classify_bigram(pair.prev, pair.curr, pair.same_keycode).as_str()
            } else {
                ""
            };
            let position = parse_bigram_id(&e.ngram_id).filter(|_| gram == 2).map_or("", |(prev, curr)| {
                classify_word_position(&recorded, prev, curr, protocol.is_some()).as_str()
            });
            let rollover = e.rollover_ratio().map(format_share_percent).unwrap_or_default();
            vec![
                text(&e.ngram_id),
                number(e.count),
                optional(e.avg_iki.map(js::round)),
                optional(e.sd.map(js::round)),
                text(class),
                text(position),
                text(&rollover),
            ]
        })
        .collect();
    let (slug, id) =
        if gram == 3 { ("analyze-trigrams", "trigram_id") } else { ("analyze-bigrams", "bigram_id") };
    entry(
        slug,
        &[id, "count", "avg_iki_ms", "sd_iki_ms", "class", "word_position", "observed_rollover_percent"],
        &rows,
    )
}
