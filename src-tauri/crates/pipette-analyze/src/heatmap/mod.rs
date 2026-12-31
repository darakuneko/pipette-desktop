// SPDX-License-Identifier: GPL-2.0-or-later
//! The Heatmap tab: a keyboard per selected layer coloured by press count,
//! reach interval or keypress duration, the ranking under it, and how layer
//! panels are selected and bonded.

mod count;
mod duration;
mod selection;
mod speed;

use indexmap::IndexMap;
use pipette_keycodes::{KeycodeGroup, KeycodeTable, SnapshotLabel, keycode_group};
use pipette_layout::pos_key;

pub use count::*;
pub use duration::*;
pub use selection::*;
pub use speed::*;

use crate::color::{Hsl, Theme, palette_color_from_intensity};
use crate::filters::KeyGroupFilter;
use crate::snapshot::KeymapSnapshot;

/// The layer panels that can be shown at once.
pub const MAX_LAYERS: usize = 4;

/// One layer of a snapshot by `"row,col"`: keycode names and their labels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayerKeycodes {
    pub keycodes: IndexMap<String, String>,
    pub label_overrides: IndexMap<String, SnapshotLabel>,
}

pub fn build_layer_keycodes(table: &KeycodeTable, snapshot: &KeymapSnapshot, layer: u32) -> LayerKeycodes {
    let mut out = LayerKeycodes::default();
    let Some(rows) = snapshot.keymap.get(layer as usize) else { return out };
    for r in 0..snapshot.rows {
        let Some(row) = rows.get(r) else { continue };
        for c in 0..snapshot.cols {
            let qmk_id = row.get(c).cloned().unwrap_or_default();
            let pos = pos_key(r as f64, c as f64);
            out.label_overrides.insert(pos.clone(), table.resolve_snapshot_label(&qmk_id));
            out.keycodes.insert(pos, qmk_id);
        }
    }
    out
}

/// `"layer:row,col"`, the key of a cell's duration data.
pub fn cell_key(layer: f64, pos: &str) -> String {
    format!("{}:{pos}", pipette_stats::js::number(layer))
}

impl KeyGroupFilter {
    /// Whether a keycode of `group` passes the filter.
    pub fn matches(self, group: KeycodeGroup) -> bool {
        match self {
            Self::All => true,
            Self::Char => group == KeycodeGroup::Char,
            Self::Modifier => group == KeycodeGroup::Modifier,
            Self::LayerOp => group == KeycodeGroup::LayerOp,
        }
    }
}

fn passes(filter: KeyGroupFilter, qmk_id: &str) -> bool {
    filter == KeyGroupFilter::All || filter.matches(keycode_group(qmk_id))
}

/// The inner keycode name of a masked one, `LT1(KC_A)` to `KC_A`.
fn inner_of(qmk_id: &str) -> &str {
    qmk_id.strip_suffix(')').and_then(|head| head.split_once('(')).map_or("", |(_, inner)| inner)
}

fn fill_by_pos<'a>(
    layer_keycodes: &LayerKeycodes,
    positions: impl IntoIterator<Item = &'a String>,
    filter: KeyGroupFilter,
    theme: Theme,
    intensity: impl Fn(&str, &str) -> Option<f64>,
) -> IndexMap<String, Hsl> {
    let mut out = IndexMap::new();
    for pos in positions {
        let Some(qmk_id) = layer_keycodes.keycodes.get(pos).filter(|id| !id.is_empty()) else { continue };
        if !passes(filter, qmk_id) {
            continue;
        }
        if let Some(fill) = intensity(pos, qmk_id).and_then(|i| palette_color_from_intensity(i, theme)) {
            out.insert(pos.clone(), fill);
        }
    }
    out
}
