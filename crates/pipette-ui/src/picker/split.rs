// SPDX-License-Identifier: GPL-2.0-or-later
//! Split tiles, a key with its shifted keycode on top
//! (src/renderer/components/keycodes/SplitKey.tsx), and the order the tiles
//! of a tab are counted in for multi-selection (tabbed-keycodes-model.ts).

use std::collections::HashMap;
use std::sync::Arc;

use pipette_keycodes::{Keycode, KeycodeTable};

use super::layouts::{DisplayLayout, key_id};

const SHIFTED: &[(&str, &str)] = &[
    ("KC_GRAVE", "KC_TILD"),
    ("KC_1", "KC_EXLM"),
    ("KC_2", "KC_AT"),
    ("KC_3", "KC_HASH"),
    ("KC_4", "KC_DLR"),
    ("KC_5", "KC_PERC"),
    ("KC_6", "KC_CIRC"),
    ("KC_7", "KC_AMPR"),
    ("KC_8", "KC_ASTR"),
    ("KC_9", "KC_LPRN"),
    ("KC_0", "KC_RPRN"),
    ("KC_MINUS", "KC_UNDS"),
    ("KC_EQUAL", "KC_PLUS"),
    ("KC_LBRACKET", "KC_LCBR"),
    ("KC_RBRACKET", "KC_RCBR"),
    ("KC_BSLASH", "KC_PIPE"),
    ("KC_SCOLON", "KC_COLN"),
    ("KC_QUOTE", "KC_DQUO"),
    ("KC_COMMA", "KC_LT"),
    ("KC_DOT", "KC_GT"),
    ("KC_SLASH", "KC_QUES"),
    // ISO / JIS
    ("KC_NONUS_HASH", "KC_TILD"),
    ("KC_NONUS_BSLASH", "KC_PIPE"),
    ("KC_RO", "KC_UNDS"),
    ("KC_JYEN", "KC_PIPE"),
];

/// Whether the name is the shifted half of a split tile.
pub fn is_shifted(qmk_id: &str) -> bool {
    SHIFTED.iter().any(|(_, shifted)| *shifted == qmk_id)
}

/// The shifted keycode of a key, if it has one.
pub fn shifted_keycode<'a>(table: &'a KeycodeTable, qmk_id: &str) -> Option<&'a Arc<Keycode>> {
    let shifted = SHIFTED.iter().find(|(base, _)| *base == qmk_id)?.1;
    table.find_keycode(shifted)
}

/// Where a tile stands in the order multi-selection counts in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileIndex {
    pub base: usize,
    pub shifted: Option<usize>,
}

/// A row of a keyboard: its height in half units, and each key's place in it.
type Row<'a> = (i64, Vec<(f64, &'a Arc<Keycode>)>);

/// The keycodes of a tab in order, and where each key stands in it.
#[derive(Debug, Default)]
pub struct Order {
    pub keycodes: Vec<Arc<Keycode>>,
    pub index: HashMap<String, TileIndex>,
}

impl Order {
    /// Adds the keycodes as they are.
    pub fn push_flat(&mut self, keycodes: &[&Arc<Keycode>]) {
        for keycode in keycodes {
            let index = TileIndex { base: self.keycodes.len(), shifted: None };
            self.index.insert(keycode.qmk_id.to_string(), index);
            self.keycodes.push(Arc::clone(keycode));
        }
    }

    /// Adds a group with its split keys expanded: the shifted keycodes first,
    /// then the keys (`expandGrouped`).
    pub fn push_group(&mut self, table: &KeycodeTable, keycodes: &[&Arc<Keycode>]) {
        let mut shifted_at = HashMap::new();
        for keycode in keycodes {
            if let Some(shifted) = shifted_keycode(table, &keycode.qmk_id) {
                shifted_at.entry(keycode.qmk_id.to_string()).or_insert(self.keycodes.len());
                self.keycodes.push(Arc::clone(shifted));
            }
        }
        for keycode in keycodes {
            let shifted = shifted_at.get(keycode.qmk_id.as_ref()).copied();
            let index = TileIndex { base: self.keycodes.len(), shifted };
            self.index.insert(keycode.qmk_id.to_string(), index);
            self.keycodes.push(Arc::clone(keycode));
        }
    }

    /// Adds the keys of a keyboard layout row by row: each row's shifted
    /// keycodes from left to right, then its keys (`expandPerRow`).
    pub fn push_rows(&mut self, table: &KeycodeTable, keycodes: &[&Arc<Keycode>], layout: &DisplayLayout) {
        let by_id: HashMap<&str, &Arc<Keycode>> =
            keycodes.iter().rev().map(|kc| (kc.qmk_id.as_ref(), *kc)).collect();
        // Rows by their half unit, keys by their place in the row.
        let mut rows: Vec<Row> = Vec::new();
        for key in &layout.kle {
            let Some(keycode) = key_id(key).and_then(|id| by_id.get(id)) else { continue };
            let y = (key.y * 2. + 0.5).floor() as i64;
            let at = match rows.iter().position(|(row, _)| *row == y) {
                Some(at) => at,
                None => {
                    rows.push((y, Vec::new()));
                    rows.len() - 1
                }
            };
            rows[at].1.push((key.x, keycode));
        }
        rows.sort_by_key(|(y, _)| *y);
        for (_, mut keys) in rows {
            keys.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut shifted_at = HashMap::new();
            for (_, keycode) in &keys {
                if let Some(shifted) = shifted_keycode(table, &keycode.qmk_id) {
                    shifted_at.insert(keycode.qmk_id.to_string(), self.keycodes.len());
                    self.keycodes.push(Arc::clone(shifted));
                }
            }
            for (_, keycode) in &keys {
                let shifted = shifted_at.get(keycode.qmk_id.as_ref()).copied();
                let index = TileIndex { base: self.keycodes.len(), shifted };
                self.index.insert(keycode.qmk_id.to_string(), index);
                self.keycodes.push(Arc::clone(keycode));
            }
        }
    }
}
