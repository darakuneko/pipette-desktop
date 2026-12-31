// SPDX-License-Identifier: GPL-2.0-or-later
//! Keypress duration: how long each key is held on average. The data is per
//! cell and layer.

use indexmap::IndexMap;
use pipette_keycodes::KeycodeTable;
use pipette_layout::pos_key;
use pipette_stats::js;
use pipette_typing_analytics::bigram_aggregate::DurationTotal;
use serde::Serialize;

use super::{LayerKeycodes, cell_key, fill_by_pos, passes};
use crate::color::{Hsl, Theme};
use crate::filters::KeyGroupFilter;
use crate::snapshot::compact_layer_op;

/// Releases below which a cell is neither painted nor ranked.
pub const MIN_DURATION_SAMPLE_COUNT: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyDurationStat {
    pub avg_ms: f64,
    pub count: f64,
}

/// By [`cell_key`].
pub type CellDurations = IndexMap<String, KeyDurationStat>;

pub fn build_cell_duration_stats(cells: &[DurationTotal]) -> CellDurations {
    cells
        .iter()
        .filter(|c| c.count >= MIN_DURATION_SAMPLE_COUNT)
        .map(|c| {
            let stat = KeyDurationStat { avg_ms: c.sum / c.count, count: c.count };
            (cell_key(c.layer, &pos_key(c.row, c.col)), stat)
        })
        .collect()
}

pub fn build_duration_fill_by_pos<'a>(
    layer: u32,
    layer_keycodes: &LayerKeycodes,
    positions: impl IntoIterator<Item = &'a String>,
    intensity_by_cell: &IndexMap<String, f64>,
    filter: KeyGroupFilter,
    theme: Theme,
) -> IndexMap<String, Hsl> {
    fill_by_pos(layer_keycodes, positions, filter, theme, |pos, _| {
        intensity_by_cell.get(&cell_key(f64::from(layer), pos)).copied()
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DurationRankingEntry {
    pub key_label: String,
    pub avg_ms: f64,
    pub count: f64,
}

/// The cells of the layers in `layer_keycodes` (the selected ones), longest
/// held first.
pub fn build_duration_ranking(
    table: &KeycodeTable,
    cells: &[DurationTotal],
    layer_keycodes: &IndexMap<u32, LayerKeycodes>,
    filter: KeyGroupFilter,
    limit: f64,
) -> Vec<DurationRankingEntry> {
    let mut entries: Vec<DurationRankingEntry> = cells
        .iter()
        .filter(|c| c.count >= MIN_DURATION_SAMPLE_COUNT)
        .filter_map(|cell| {
            let pos = pos_key(cell.row, cell.col);
            let layer = (cell.layer >= 0.0 && cell.layer.fract() == 0.0).then_some(cell.layer as u32)?;
            let qmk_id = layer_keycodes.get(&layer)?.keycodes.get(&pos).filter(|id| !id.is_empty())?;
            if !passes(filter, qmk_id) {
                return None;
            }
            let label = table.resolve_snapshot_label(qmk_id);
            let name = if label.outer.is_empty() { qmk_id } else { &label.outer };
            Some(DurationRankingEntry {
                key_label: compact_layer_op(name),
                avg_ms: cell.sum / cell.count,
                count: cell.count,
            })
        })
        .collect();
    entries.sort_by(|a, b| js::compare(b.avg_ms, a.avg_ms));
    entries.truncate(limit.max(0.0) as usize);
    entries
}
