// SPDX-License-Identifier: GPL-2.0-or-later
//! Which layers have a panel and which panels are bonded into one ranking.

use super::MAX_LAYERS;

/// The group that holds a layer.
pub fn group_of(groups: &[Vec<u32>], layer: u32) -> Option<usize> {
    groups.iter().position(|g| g.contains(&layer))
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToggleLayerResult {
    pub selected_layers: Vec<u32>,
    pub groups: Vec<Vec<u32>>,
    /// A deselected layer drops a pending merge.
    pub clear_merge_candidate: bool,
}

/// Selects or deselects a layer; `None` when nothing changes (the last layer,
/// or one past the maximum).
pub fn toggle_layer_selection(
    selected: &[u32],
    groups: &[Vec<u32>],
    layer: u32,
) -> Option<ToggleLayerResult> {
    if selected.contains(&layer) {
        if selected.len() == 1 {
            return None;
        }
        return Some(ToggleLayerResult {
            selected_layers: selected.iter().copied().filter(|&l| l != layer).collect(),
            groups: groups
                .iter()
                .map(|g| g.iter().copied().filter(|&l| l != layer).collect::<Vec<_>>())
                .filter(|g| !g.is_empty())
                .collect(),
            clear_merge_candidate: true,
        });
    }
    if selected.len() >= MAX_LAYERS {
        return None;
    }
    let mut selected_layers = selected.to_vec();
    selected_layers.push(layer);
    selected_layers.sort_unstable();
    let mut groups = groups.to_vec();
    groups.push(vec![layer]);
    Some(ToggleLayerResult { selected_layers, groups, clear_merge_candidate: false })
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyboardClickResult {
    /// Set when the click changed the bonding.
    pub groups: Option<Vec<Vec<u32>>>,
    pub merge_candidate: Option<u32>,
}

/// The groups with two of them joined at the earlier place.
fn merge(groups: &[Vec<u32>], a: usize, b: usize) -> Vec<Vec<u32>> {
    let mut merged: Vec<u32> = groups[a].iter().chain(&groups[b]).copied().collect();
    merged.sort_unstable();
    merged.dedup();
    let mut out = Vec::new();
    for (i, group) in groups.iter().enumerate() {
        if i == a.min(b) {
            out.push(merged.clone());
        } else if i != a && i != b {
            out.push(group.clone());
        }
    }
    out
}

/// A click on a panel: a bonded one splits off; a lone one joins the only
/// bonded group, or else is picked, and a second pick joins the two.
pub fn resolve_keyboard_click(
    groups: &[Vec<u32>],
    layer: u32,
    merge_candidate: Option<u32>,
) -> KeyboardClickResult {
    if let Some(candidate) = merge_candidate {
        let none = KeyboardClickResult { groups: None, merge_candidate: None };
        if candidate == layer {
            return none;
        }
        return match (group_of(groups, candidate), group_of(groups, layer)) {
            (Some(a), Some(b)) if a != b => {
                KeyboardClickResult { groups: Some(merge(groups, a, b)), merge_candidate: None }
            }
            _ => none,
        };
    }
    let current = group_of(groups, layer);
    if current.is_some_and(|i| groups[i].len() > 1) {
        let mut out = Vec::new();
        for group in groups {
            if group.contains(&layer) {
                let without: Vec<u32> = group.iter().copied().filter(|&l| l != layer).collect();
                if !without.is_empty() {
                    out.push(without);
                }
                out.push(vec![layer]);
            } else {
                out.push(group.clone());
            }
        }
        return KeyboardClickResult { groups: Some(out), merge_candidate: None };
    }
    let mut bonded = groups.iter().enumerate().filter(|(_, g)| g.len() > 1).map(|(i, _)| i);
    if let (Some(only), None, Some(current)) = (bonded.next(), bonded.next(), current) {
        return KeyboardClickResult { groups: Some(merge(groups, only, current)), merge_candidate: None };
    }
    KeyboardClickResult { groups: None, merge_candidate: Some(layer) }
}
