// SPDX-License-Identifier: GPL-2.0-or-later
//! Press counts: normalization, the key group filter and the rankings of the
//! layer groups.

use std::collections::HashMap;

use indexmap::{IndexMap, IndexSet};
use pipette_keycodes::{KeycodeGroup, KeycodeTable, keycode_group};
use pipette_stats::locale::{self, Locale};
use pipette_stats::{RangeMs, js};
use serde::Serialize;

use super::{LayerKeycodes, inner_of};
use crate::ergonomics::{HeatCell, HeatmapByCell, add_cells};
use crate::filters::{AggregateMode, HeatmapNormalization, KeyGroupFilter};
use crate::snapshot::compact_layer_op;

/// The presses of each selected layer.
pub type LayerCells = IndexMap<u32, HeatmapByCell>;

/// A count in the chosen normalization; `raw_total` is what the share is
/// taken of.
pub fn make_scale(
    raw_total: f64,
    range: RangeMs,
    normalization: HeatmapNormalization,
) -> impl Fn(f64) -> f64 {
    let hours = js::max(1.0 / 60.0, (range.to_ms - range.from_ms) / 3_600_000.0);
    move |v| match normalization {
        HeatmapNormalization::PerHour => v / hours,
        HeatmapNormalization::ShareOfTotal => {
            if raw_total > 0.0 {
                (v / raw_total) * 100.0
            } else {
                0.0
            }
        }
        HeatmapNormalization::Absolute => v,
    }
}

fn group_sum(group: &[u32], layer_cells: &LayerCells) -> (HeatmapByCell, f64) {
    let mut sum = HeatmapByCell::new();
    for layer in group {
        if let Some(cells) = layer_cells.get(layer) {
            add_cells(&mut sum, cells);
        }
    }
    let total = sum.values().fold(0.0, |total, c| total + c.total);
    (sum, total)
}

/// The presses of a group of layers by position, normalized.
pub fn sum_and_normalize_group_cells(
    group: &[u32],
    layer_cells: &LayerCells,
    range: RangeMs,
    normalization: HeatmapNormalization,
) -> HeatmapByCell {
    let (mut sum, total) = group_sum(group, layer_cells);
    let scale = make_scale(total, range, normalization);
    for cell in sum.values_mut() {
        *cell = HeatCell { total: scale(cell.total), tap: scale(cell.tap), hold: scale(cell.hold) };
    }
    sum
}

/// The cells of the keys of a group. A masked key keeps the parts whose
/// keycode is in the group: holds for the outer one, taps for the inner.
pub fn filter_cells_by_group(
    table: &KeycodeTable,
    cells: &HeatmapByCell,
    keycodes: &IndexMap<String, String>,
    filter: KeyGroupFilter,
) -> HeatmapByCell {
    if filter == KeyGroupFilter::All {
        return cells.clone();
    }
    let mut out = HeatmapByCell::new();
    for (pos, cell) in cells {
        let qmk_id = keycodes.get(pos).map_or("", String::as_str);
        let masked = table.resolve_snapshot_label(qmk_id).masked;
        let outer = filter.matches(keycode_group(qmk_id));
        let inner = masked && filter.matches(keycode_group(inner_of(qmk_id)));
        if !outer && !inner {
            continue;
        }
        if !masked {
            out.insert(pos.clone(), *cell);
            continue;
        }
        out.insert(
            pos.clone(),
            HeatCell {
                total: if outer { cell.total } else { 0.0 },
                tap: if inner { cell.tap } else { 0.0 },
                hold: if outer { cell.hold } else { 0.0 },
            },
        );
    }
    out
}

/// The highest values a panel's colours are relative to: holds or, without
/// any, totals for the key, and taps for its inner part.
pub fn heatmap_maxima(cells: &HeatmapByCell) -> (f64, f64) {
    cells.values().fold((0.0, 0.0), |(outer, tap), cell| {
        let value = if cell.hold > 0.0 { cell.hold } else { cell.total };
        (if value > outer { value } else { outer }, if cell.tap > tap { cell.tap } else { tap })
    })
}

/// A row of a group's ranking.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingEntry {
    /// Unique within the ranking.
    pub display_label: String,
    pub key_label: String,
    pub layer_label: String,
    pub matrix_label: String,
    pub count: f64,
    /// The cells to highlight.
    pub cells_by_layer: IndexMap<u32, IndexSet<String>>,
}

struct Raw {
    label: String,
    layer: u32,
    pos: String,
    count: f64,
    group: KeycodeGroup,
}

pub struct RankingInput<'a> {
    pub layer_cells: &'a LayerCells,
    pub layer_keycodes: &'a IndexMap<u32, LayerKeycodes>,
    /// The layout's key positions.
    pub positions: &'a [String],
    pub range: RangeMs,
    pub normalization: HeatmapNormalization,
    pub aggregate_mode: AggregateMode,
    pub key_group_filter: KeyGroupFilter,
    pub limit: f64,
}

/// The most pressed keys of a group of layers: per cell, or per printed
/// character across cells. A masked key counts as two, its holds under the
/// outer label and its taps under the inner one.
pub fn build_group_rankings(
    table: &KeycodeTable,
    group: &[u32],
    input: &RankingInput<'_>,
) -> Vec<RankingEntry> {
    let (_, total) = group_sum(group, input.layer_cells);
    let scale = make_scale(total, input.range, input.normalization);
    let mut raw = Vec::new();
    for &layer in group {
        let keycodes = input.layer_keycodes.get(&layer).map(|k| &k.keycodes);
        let cells = input.layer_cells.get(&layer);
        for pos in input.positions {
            let qmk_id = keycodes.and_then(|k| k.get(pos)).map_or("", String::as_str);
            let label = table.resolve_snapshot_label(qmk_id);
            let cell = cells.and_then(|c| c.get(pos)).copied().unwrap_or_default();
            let total = scale(cell.total);
            let tap = scale(cell.tap);
            let entry = |label: String, count, group| Raw { label, layer, pos: pos.clone(), count, group };
            if label.masked {
                if !label.outer.is_empty() {
                    raw.push(entry(compact_layer_op(&label.outer), total - tap, keycode_group(qmk_id)));
                }
                if !label.inner.is_empty() {
                    raw.push(entry(label.inner, tap, keycode_group(inner_of(qmk_id))));
                }
            } else {
                let name = [label.outer.as_str(), qmk_id, pos.as_str()]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .unwrap_or_default();
                raw.push(entry(compact_layer_op(name), total, keycode_group(qmk_id)));
            }
        }
    }
    raw.retain(|r| input.key_group_filter.matches(r.group));

    let mut entries: Vec<RankingEntry> = if input.aggregate_mode == AggregateMode::Char {
        let mut by_label: IndexMap<String, RankingEntry> = IndexMap::new();
        for r in raw {
            let e = by_label.entry(r.label.clone()).or_insert_with(|| RankingEntry {
                display_label: r.label.clone(),
                key_label: r.label.clone(),
                layer_label: String::new(),
                matrix_label: String::new(),
                count: 0.0,
                cells_by_layer: IndexMap::new(),
            });
            e.count += r.count;
            e.cells_by_layer.entry(r.layer).or_default().insert(r.pos);
        }
        by_label.into_values().collect()
    } else {
        let multi_layer = group.len() > 1;
        let mut frequency: HashMap<String, usize> = HashMap::new();
        for r in &raw {
            *frequency.entry(r.label.clone()).or_insert(0) += 1;
        }
        raw.into_iter()
            .map(|r| {
                let (row, col) = r.pos.split_once(',').unwrap_or((&r.pos, "undefined"));
                let matrix_label = format!("Row:{row} Col:{col}");
                let layer_label = if multi_layer { format!("L{}", r.layer) } else { String::new() };
                let display_label = if multi_layer {
                    format!("{} Layer{} {matrix_label}", r.label, r.layer)
                } else if frequency.get(&r.label).copied().unwrap_or(0) > 1 {
                    format!("{} {matrix_label}", r.label)
                } else {
                    r.label.clone()
                };
                RankingEntry {
                    display_label,
                    key_label: r.label,
                    layer_label,
                    matrix_label,
                    count: r.count,
                    cells_by_layer: IndexMap::from([(r.layer, IndexSet::from([r.pos]))]),
                }
            })
            .collect()
    };
    entries.sort_by(|a, b| js::compare(b.count, a.count));
    entries.truncate(input.limit.max(0.0) as usize);
    entries
}

/// A ranking count as the table shows it.
pub fn format_ranking_count(locale: Locale, count: f64, normalization: HeatmapNormalization) -> String {
    match normalization {
        HeatmapNormalization::ShareOfTotal => format!("{}%", js::to_fixed(count, 2)),
        HeatmapNormalization::PerHour => format!("{}/h", js::to_fixed(count, 1)),
        HeatmapNormalization::Absolute => locale::rounded(locale, count),
    }
}
