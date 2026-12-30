// SPDX-License-Identifier: GPL-2.0-or-later
//! "Apply to keymap" of a key label layout. A key label map only changes what
//! is displayed; this decides whether it is a pure permutation of QWERTY keys
//! (Colemak, Dvorak, ...) that can rewrite the keymap, so that the keys type
//! the labelled characters.
//!
//! The `keymapApplicable` flag of a stored map is only the author's hint; the
//! map's own data decides.

use std::collections::HashSet;

use indexmap::IndexMap;

use crate::layout_parse::{first_code_point, parse_layout_entry, reverse_map};
use crate::masks::{
    build_mod_mask_keycode, extract_basic_key, extract_lt_layer, extract_mod_mask, is_mod_mask_keycode,
};
use crate::table::KeycodeTable;

/// Which key names a layout replaces with which. Only
/// [`build_keymap_rewrite_table`] makes one, so a key label map, whose values
/// are labels, cannot stand in for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeymapRewriteTable(IndexMap<String, String>);

impl KeymapRewriteTable {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The name that replaces `source`.
    pub fn get(&self, source: &str) -> Option<&str> {
        self.0.get(source).map(String::as_str)
    }

    /// Source and replacement names, in the order of the map.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(source, target)| (source.as_str(), target.as_str()))
    }
}

/// The rewrite table of a key label `map`. Every entry must be a swap of one
/// QWERTY character for another, and the table must be closed: each target is
/// also a source. Otherwise there is no table at all, and the error says why.
pub fn build_keymap_rewrite_table(
    keycodes: &KeycodeTable,
    map: &IndexMap<String, String>,
) -> Result<KeymapRewriteTable, String> {
    let reverse = reverse_map(&IndexMap::new());
    let mut table = IndexMap::new();
    let mut used_targets = HashSet::new();

    for (qmk_id, label) in map {
        if keycodes.find_keycode(qmk_id).is_none() {
            return Err(format!("Unknown source keycode: {qmk_id}"));
        }
        // Rewriting a composite source would replace it with a basic keycode
        // and lose its modifiers, layer or tap dance.
        if !keycodes.is_basic(qmk_id) {
            return Err(format!("{qmk_id} is not a plain basic keycode"));
        }
        // A label that is a keycode name shows that keycode's label; it is not
        // a character.
        if keycodes.find_keycode(label).is_some() {
            return Err(format!("{qmk_id}: \"{label}\" is a keycode passthrough, not a character"));
        }
        let entry = parse_layout_entry(label);
        if entry.shift.is_some() {
            return Err(format!("{qmk_id}: \"{label}\" has a shift pair, cannot flatten to one keycode"));
        }
        let mut chars = entry.base.chars();
        let (Some(first), None) = (first_code_point(&entry.base), chars.nth(1)) else {
            return Err(format!("{qmk_id}: base \"{}\" is not exactly one character", entry.base));
        };
        let Some(target) = reverse.get(&first.to_string().to_lowercase()) else {
            return Err(format!("{qmk_id}: no QWERTY keycode produces \"{first}\""));
        };
        if !used_targets.insert(target) {
            return Err(format!("Duplicate replacement target: {target}"));
        }
        table.insert(qmk_id.clone(), target.clone());
    }

    // A target that is not a source keeps sending its character while another
    // key takes it over, and the character of that other key is lost.
    if let Some(target) = table.values().find(|target| !table.contains_key(*target)) {
        return Err(format!(
            "Map is not closed: target keycode {target} has no source entry of its own \
             (add one, even if it maps back to itself)"
        ));
    }
    Ok(KeymapRewriteTable(table))
}

/// `code` with its plain key replaced.
fn rewrite_basic(keycodes: &KeycodeTable, code: i64, table: &KeymapRewriteTable) -> i64 {
    match table.get(&keycodes.serialize(code)) {
        Some(replacement) => keycodes.deserialize(replacement),
        None => code,
    }
}

/// One keycode rewritten by the table. Mod-mask, layer-tap and mod-tap keys
/// keep their outer part and swap the inner key. Other composites stay as
/// they are, and so does a code the table does not change.
pub fn rewrite_numeric_keycode(
    keycodes: &KeycodeTable,
    code: impl Into<i64>,
    table: &KeymapRewriteTable,
) -> i64 {
    let code = code.into();
    let basic = extract_basic_key(code);
    let rewrite_inner = |rebuild: &dyn Fn(i64) -> i64| {
        let new_basic = rewrite_basic(keycodes, basic, table);
        if new_basic == basic { code } else { rebuild(new_basic) }
    };
    if keycodes.is_mod_tap_keycode(code) {
        let mods = extract_mod_mask(code);
        // Without modifiers the number is not a mod-tap composite, and
        // rebuilding it would drop the mod-tap base.
        if mods == 0 {
            return code;
        }
        return rewrite_inner(&|key| keycodes.build_mod_tap_keycode(mods, key));
    }
    if keycodes.is_lt_keycode(code) {
        let layer = extract_lt_layer(code);
        return rewrite_inner(&|key| keycodes.build_lt_keycode(layer, key));
    }
    if is_mod_mask_keycode(code) {
        let mods = extract_mod_mask(code);
        return rewrite_inner(&|key| build_mod_mask_keycode(mods, key));
    }
    if code < 0x0100 {
        return rewrite_basic(keycodes, code, table);
    }
    code
}

#[cfg(test)]
mod tests;
