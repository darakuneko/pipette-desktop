// SPDX-License-Identifier: GPL-2.0-or-later
//! Resolving a matrix position against the active layers, and the edges
//! between two polled frames.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use pipette_keycodes::KeycodeTable;

use crate::matrix::char_map::{extract_lm_layer, extract_lt_layer, extract_mo_layer};

/// A matrix position as `(row, col)`.
pub type MatrixKey = (u32, u32);

/// The keycodes of a keymap.
pub trait KeymapLookup {
    fn keycode_at(&self, layer: u32, row: u32, col: u32) -> Option<u16>;
}

/// Keyed by `(layer, row, col)`.
impl KeymapLookup for HashMap<(u32, u32, u32), u16> {
    fn keycode_at(&self, layer: u32, row: u32, col: u32) -> Option<u16> {
        self.get(&(layer, row, col)).copied()
    }
}

/// Keyed by `(layer, row, col)`.
impl KeymapLookup for BTreeMap<(u32, u32, u32), u16> {
    fn keycode_at(&self, layer: u32, row: u32, col: u32) -> Option<u16> {
        self.get(&(layer, row, col)).copied()
    }
}

/// The layer an `MO`, `LT` or `LM` keycode switches to.
pub fn extract_switch_layer(table: &KeycodeTable, code: u16) -> Option<u32> {
    extract_mo_layer(code).or_else(|| extract_lt_layer(code)).or_else(|| extract_lm_layer(table, code))
}

/// The keycode of a position and the layer it comes from: the first of
/// `sorted_layers` that is not transparent, else the base layer's.
pub fn resolve_effective_code_with_layer(
    row: u32,
    col: u32,
    keymap: &dyn KeymapLookup,
    sorted_layers: &[u32],
    base_layer: u32,
) -> Option<(u16, u32)> {
    sorted_layers
        .iter()
        .find_map(|&layer| {
            let code = keymap.keycode_at(layer, row, col).filter(|&code| code != 0x01)?;
            Some((code, layer))
        })
        .or_else(|| keymap.keycode_at(base_layer, row, col).map(|code| (code, base_layer)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatrixEdge {
    pub key: MatrixKey,
    pub is_press: bool,
}

/// The keys whose state changed between two frames, by row then column.
pub fn matrix_frame_edges(prev: &BTreeSet<MatrixKey>, pressed: &BTreeSet<MatrixKey>) -> Vec<MatrixEdge> {
    let mut edges: Vec<MatrixEdge> = prev
        .difference(pressed)
        .map(|&key| MatrixEdge { key, is_press: false })
        .chain(pressed.difference(prev).map(|&key| MatrixEdge { key, is_press: true }))
        .collect();
    edges.sort_by_key(|edge| edge.key);
    edges
}
