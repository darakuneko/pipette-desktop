// SPDX-License-Identifier: GPL-2.0-or-later
//! What the Heatmap tab shows: a keyboard for each selected layer, coloured
//! by press count, reach interval or keypress duration, and the ranking.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::SharedString;
use indexmap::IndexMap;
use pipette_analyze::bigram::ALL_PAIRS_LIMIT;
use pipette_analyze::color::Hsl;
use pipette_analyze::ergonomics::HeatmapByCell;
use pipette_analyze::filters::{HeatmapFilters, HeatmapMode};
use pipette_analyze::heatmap::{
    LayerCells, LayerKeycodes, MIN_DURATION_SAMPLE_COUNT, MIN_SPEED_SAMPLE_COUNT, RankingEntry, RankingInput,
    build_cell_duration_stats, build_duration_fill_by_pos, build_duration_ranking, build_group_rankings,
    build_keycode_speed_map, build_layer_keycodes, build_speed_fill_by_pos, build_speed_ranking,
    filter_cells_by_group, format_ranking_count, group_of, heatmap_maxima, normalize_avg_intensity,
    sum_and_normalize_group_cells,
};
use pipette_analyze::snapshot::{KeymapSnapshot, SnapshotLayout, build_snapshot_qmk_by_code};
use pipette_i18n::{Args, Catalog};
use pipette_layout::{KleKey, LayoutOptionValues, MatrixPos, visible_keys};
use pipette_stats::format::fmt_ms;
use pipette_stats::locale;

use super::model::{Format, Input};
use super::ports::Data;
use super::text::t;
use crate::keyboard::{
    Fill, Heatmap, HeatmapCell, KeyLegend, KeyMarks, KeyboardOptions, KeyboardProps, Slot,
};

/// The keyboard of one selected layer.
pub struct Panel {
    pub layer: u32,
    pub bonded: bool,
    pub props: KeyboardProps,
}

pub enum Ranking {
    /// The presses of each group of layers, side by side.
    Count {
        groups: Vec<SharedString>,
        /// The rows of each group, each with its count as written.
        entries: Vec<Vec<(RankingEntry, SharedString)>>,
        /// Whether a group holds more than one layer.
        show_layer: bool,
    },
    /// The keys by an average, longest first.
    Flat {
        /// Key, average and count as written.
        entries: Vec<[SharedString; 3]>,
        value_name: SharedString,
        empty: SharedString,
    },
}

pub struct Shown {
    pub filters: HeatmapFilters,
    pub panels: Vec<Panel>,
    /// How many layers the keymap has.
    pub layers: usize,
    pub ranking: Ranking,
    /// Lines under the controls.
    pub notes: Vec<SharedString>,
}

pub enum HeatmapModel {
    /// No keymap of this device covers the period.
    NoSnapshot,
    /// The keymap was saved without its layout.
    NoLayout,
    Shown(Shown),
}

/// `"row,col"` as a matrix position.
fn matrix_pos(pos: &str) -> Option<MatrixPos> {
    let (row, col) = pos.split_once(',')?;
    Some(MatrixPos::new(row.parse().ok()?, col.parse().ok()?))
}

fn legends(keys: &[KleKey], keycodes: &LayerKeycodes) -> HashMap<Slot, KeyLegend> {
    keys.iter()
        .filter_map(Slot::of)
        .filter_map(|slot| {
            let Slot::Key(pos) = slot else { return None };
            let label = keycodes.label_overrides.get(&pos.pos_key())?;
            let legend = KeyLegend {
                outer: label.outer.clone().into(),
                inner: label.inner.clone().into(),
                masked: label.masked,
            };
            Some((slot, legend))
        })
        .collect()
}

/// The fills of a layer's keys from colours by position.
fn fills(by_pos: IndexMap<String, Hsl>) -> HashMap<Slot, Fill> {
    by_pos
        .into_iter()
        .filter_map(|(pos, color)| {
            let color = crate::keyboard::Hsl { hue: color.h, saturation: color.s, lightness: color.l };
            Some((Slot::Key(matrix_pos(&pos)?), Fill::Hsl(color)))
        })
        .collect()
}

fn heatmap_of(cells: &HeatmapByCell) -> Heatmap {
    let (outer, tap) = heatmap_maxima(cells);
    let cells = cells
        .iter()
        .filter_map(|(pos, c)| {
            Some((matrix_pos(pos)?, HeatmapCell { total: c.total, tap: c.tap, hold: c.hold }))
        })
        .collect();
    Heatmap { cells, max_total: outer, max_tap: tap, max_hold: outer }
}

fn with_args(catalog: &Catalog, key: &str, name: &str, value: f64) -> SharedString {
    catalog.t(key, &Args::new().with(name, value)).into()
}

/// The parts of the model that the modes share.
struct Board<'a> {
    keymap: &'a KeymapSnapshot,
    positions: Vec<String>,
    keycodes: IndexMap<u32, LayerKeycodes>,
}

/// Colours and ranking of one mode.
struct Painted {
    marks: Vec<KeyMarks>,
    ranking: Ranking,
    notes: Vec<SharedString>,
}

pub fn build(input: &Input, format: &Format) -> HeatmapModel {
    let Some(keymap) = input.keymap() else { return HeatmapModel::NoSnapshot };
    let Some(layout) = keymap.layout.as_ref().filter(|l| !l.keys.is_empty()) else {
        return HeatmapModel::NoLayout;
    };
    let filters = input.heatmap.clone();
    let keys: Arc<[KleKey]> = visible_keys(&layout.keys, &LayoutOptionValues::default()).into();
    let keycodes = filters
        .selected_layers
        .iter()
        .map(|&layer| (layer, build_layer_keycodes(&format.table, keymap, layer)))
        .collect();
    let board = Board { keymap, positions: SnapshotLayout::positions(layout), keycodes };
    let painted = match filters.mode {
        HeatmapMode::Count => counts(input, format, &board),
        HeatmapMode::Speed => speeds(input, format, &board),
        HeatmapMode::Duration => durations(input, format, &board),
    };
    let scale = if filters.selected_layers.len() == 1 { 1. } else { 0.5 };
    let panels = filters
        .selected_layers
        .iter()
        .zip(painted.marks)
        .map(|(&layer, marks)| {
            let group = group_of(&filters.groups, layer).unwrap_or_default();
            let legends = board.keycodes.get(&layer).map(|k| legends(&keys, k)).unwrap_or_default();
            let options = KeyboardOptions {
                read_only: true,
                label: with_args(&format.catalog, "analyze.keyHeatmap.layerOption", "i", f64::from(layer)),
                ..KeyboardOptions::default()
            };
            let props = KeyboardProps {
                keys: Arc::clone(&keys),
                legends: Arc::new(legends),
                scale,
                marks,
                wires: None,
                options,
            };
            let bonded = filters.groups.get(group).is_some_and(|g| g.len() > 1);
            Panel { layer, bonded, props }
        })
        .collect();
    HeatmapModel::Shown(Shown {
        panels,
        layers: keymap.layers.max(1),
        ranking: painted.ranking,
        notes: painted.notes,
        filters,
    })
}

fn counts(input: &Input, format: &Format, board: &Board<'_>) -> Painted {
    let Format { catalog, locale, table, .. } = format;
    let filters = &input.heatmap;
    let cells: LayerCells = input
        .rows
        .layers
        .iter()
        .filter_map(|(layer, data)| match data.as_ref() {
            Data::LayerHeat(cells) => Some((*layer, cells.clone())),
            _ => None,
        })
        .collect();
    let empty = IndexMap::new();
    let marks = filters
        .selected_layers
        .iter()
        .map(|&layer| {
            let sum = sum_and_normalize_group_cells(&[layer], &cells, input.range, filters.normalization);
            let keycodes = board.keycodes.get(&layer).map_or(&empty, |k| &k.keycodes);
            let shown = filter_cells_by_group(table, &sum, keycodes, filters.key_group_filter);
            KeyMarks { heatmap: Some(Arc::new(heatmap_of(&shown))), ..KeyMarks::default() }
        })
        .collect();
    let ranking_input = RankingInput {
        layer_cells: &cells,
        layer_keycodes: &board.keycodes,
        positions: &board.positions,
        range: input.range,
        normalization: filters.normalization,
        aggregate_mode: filters.aggregate_mode,
        key_group_filter: filters.key_group_filter,
        limit: filters.frequent_used_n,
    };
    let entries = filters
        .groups
        .iter()
        .map(|group| {
            build_group_rankings(table, group, &ranking_input)
                .into_iter()
                .map(|entry| {
                    let count = format_ranking_count(*locale, entry.count, filters.normalization);
                    (entry, count.into())
                })
                .collect()
        })
        .collect();
    let groups = filters
        .groups
        .iter()
        .map(|group| match group.as_slice() {
            [layer] => with_args(catalog, "analyze.keyHeatmap.layerOption", "i", f64::from(*layer)),
            layers => {
                let layers = layers.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
                catalog.t("analyze.keyHeatmap.layerOptionMulti", &Args::new().with("layers", layers)).into()
            }
        })
        .collect();
    let show_layer = filters.groups.iter().any(|g| g.len() > 1);
    Painted { marks, ranking: Ranking::Count { groups, entries, show_layer }, notes: Vec::new() }
}

fn marks_of(fills_by_layer: impl Iterator<Item = IndexMap<String, Hsl>>) -> Vec<KeyMarks> {
    fills_by_layer.map(|by_pos| KeyMarks { fills: Arc::new(fills(by_pos)), ..KeyMarks::default() }).collect()
}

fn speeds(input: &Input, format: &Format, board: &Board<'_>) -> Painted {
    let Format { catalog, locale, table, .. } = format;
    let filters = &input.heatmap;
    let speeds = build_keycode_speed_map(input.rows.bigrams());
    let intensity = normalize_avg_intensity(&speeds, |s| s.avg_iki);
    let protocol = board.keymap.vial_protocol;
    let marks = marks_of(filters.selected_layers.iter().map(|layer| {
        board.keycodes.get(layer).map_or_else(IndexMap::new, |keycodes| {
            let group = filters.key_group_filter;
            build_speed_fill_by_pos(
                table,
                keycodes,
                &board.positions,
                &intensity,
                group,
                input.theme,
                protocol,
            )
        })
    }));
    let names = build_snapshot_qmk_by_code(table, board.keymap);
    let entries = build_speed_ranking(
        table,
        &speeds,
        filters.key_group_filter,
        filters.frequent_used_n,
        protocol,
        Some(&names),
    )
    .into_iter()
    .map(|e| [e.key_label.into(), fmt_ms(Some(e.avg_iki)).into(), locale::number(*locale, e.count).into()])
    .collect();
    let mut notes =
        vec![with_args(catalog, "analyze.keyHeatmap.speed.minSampleNote", "n", MIN_SPEED_SAMPLE_COUNT)];
    if input.rows.bigrams_truncated() {
        notes.push(with_args(catalog, "analyze.keyHeatmap.speed.cappedNotice", "limit", ALL_PAIRS_LIMIT));
    }
    let ranking = Ranking::Flat {
        entries,
        value_name: t(catalog, "analyze.keyHeatmap.speed.colAvgIki"),
        empty: t(catalog, "analyze.keyHeatmap.speed.empty"),
    };
    Painted { marks, ranking, notes }
}

fn durations(input: &Input, format: &Format, board: &Board<'_>) -> Painted {
    let Format { catalog, locale, table, .. } = format;
    let filters = &input.heatmap;
    let cells = input.rows.durations();
    let stats = build_cell_duration_stats(cells);
    let intensity = normalize_avg_intensity(&stats, |s| s.avg_ms);
    let marks = marks_of(filters.selected_layers.iter().map(|&layer| {
        board.keycodes.get(&layer).map_or_else(IndexMap::new, |keycodes| {
            let group = filters.key_group_filter;
            build_duration_fill_by_pos(layer, keycodes, &board.positions, &intensity, group, input.theme)
        })
    }));
    let entries = build_duration_ranking(
        table,
        cells,
        &board.keycodes,
        filters.key_group_filter,
        filters.frequent_used_n,
    )
    .into_iter()
    .map(|e| [e.key_label.into(), fmt_ms(Some(e.avg_ms)).into(), locale::number(*locale, e.count).into()])
    .collect();
    let ranking = Ranking::Flat {
        entries,
        value_name: t(catalog, "analyze.keyHeatmap.duration.colAvgDuration"),
        empty: t(catalog, "analyze.keyHeatmap.duration.empty"),
    };
    let note =
        with_args(catalog, "analyze.keyHeatmap.duration.minSampleNote", "n", MIN_DURATION_SAMPLE_COUNT);
    Painted { marks, ranking, notes: vec![note] }
}
