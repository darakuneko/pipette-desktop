// SPDX-License-Identifier: GPL-2.0-or-later
//! What the keymap editor derives from the keyboard and its settings: the
//! layout options in effect, the keys drawn and the order they are walked in.

use pipette_js_json::Value;
use pipette_layout::{
    KeyboardDefinition, KleKey, LayoutOption, LayoutOptionValues, MatrixPos, filter_visible_keys,
    parse_layout_labels, unpack_layout_options, visible_keys,
};
use pipette_session::{Keyboard, Slot, selectable_keys, sort_by_view_matrix};

use crate::keyboard::Slot as DrawnSlot;

/// The definition's layout options; empty without any.
pub fn layout_options(keyboard: &Keyboard) -> Vec<LayoutOption> {
    let Some(definition) = &keyboard.data.definition else { return Vec::new() };
    let definition = KeyboardDefinition::from_value(definition.clone());
    parse_layout_labels(definition.layout_labels())
}

/// The chosen value of every layout option.
pub fn layout_values(keyboard: &Keyboard) -> LayoutOptionValues {
    let packed = keyboard.data.layout_options;
    unpack_layout_options(packed as i64, &layout_options(keyboard))
}

/// The keys drawn with the chosen layout options.
pub fn drawn_keys(keyboard: &Keyboard) -> Vec<KleKey> {
    visible_keys(&keyboard.layout.keys, &layout_values(keyboard))
}

/// The one ordered list of keys: Auto Move, Shift+click ranges and paste
/// targets walk it.
pub fn walk(keyboard: &Keyboard, view_matrix: Option<&Value>) -> Vec<MatrixPos> {
    let keys = selectable_keys(&keyboard.layout.keys, &layout_values(keyboard));
    sort_by_view_matrix(&keys, view_matrix)
}

/// The session's place of a drawn slot; `None` outside the matrix.
pub fn session_slot(slot: DrawnSlot) -> Option<Slot> {
    Some(match slot {
        DrawnSlot::Key(pos) => {
            Slot::Key { row: u8::try_from(pos.row).ok()?, col: u8::try_from(pos.col).ok()? }
        }
        DrawnSlot::Encoder(pos) => {
            Slot::Encoder { index: u8::try_from(pos.index).ok()?, direction: pos.direction }
        }
    })
}

pub fn drawn_slot(slot: Slot) -> DrawnSlot {
    match slot {
        Slot::Key { row, col } => DrawnSlot::Key(MatrixPos::new(row.into(), col.into())),
        Slot::Encoder { index, direction } => {
            DrawnSlot::Encoder(pipette_layout::EncoderPos::new(index.into(), direction))
        }
    }
}

/// What the unlock dialog draws so that every unlock key of the layout shows
/// (`computeUnlockKeyView`).
#[derive(Debug, Default, PartialEq)]
pub struct UnlockKeys {
    /// Unlock positions with no drawable key in the layout, in their order.
    pub missing: Vec<(u8, u8)>,
    /// The layout options of the dialog's drawing only; nothing is written.
    pub options: LayoutOptionValues,
}

/// An unlock key hidden by the chosen layout option switches its group to
/// that key's option. A group whose chosen option already shows an unlock key
/// stays, and of several hidden unlock keys that need different options of
/// one group, the first wins.
pub fn unlock_keys_view(
    keys: &[KleKey],
    unlock_keys: &[(u8, u8)],
    options: &LayoutOptionValues,
) -> UnlockKeys {
    let wanted = |pos: MatrixPos| unlock_keys.iter().any(|&(r, c)| pos == MatrixPos::new(r.into(), c.into()));
    // Encoders and decals cannot stand for a matrix position.
    let candidates: Vec<KleKey> =
        keys.iter().filter(|k| !k.decal && k.matrix_pos().is_some()).cloned().collect();
    let at = |row: u8, col: u8| MatrixPos::new(row.into(), col.into());
    // With no layout read yet every position would look missing.
    let missing = if keys.is_empty() {
        Vec::new()
    } else {
        unlock_keys
            .iter()
            .filter(|&&(r, c)| !candidates.iter().any(|k| k.matrix_pos() == Some(at(r, c))))
            .copied()
            .collect()
    };
    let mut shown = options.clone();
    // With no options every key is shown; choosing for one group would hide
    // the other choices.
    if options.is_empty() {
        return UnlockKeys { missing, options: shown };
    }
    let group = |key: &KleKey| (key.layout_index >= 0.).then_some(key.layout_index as u32);
    let mut pinned = Vec::new();
    let mut visible = Vec::new();
    for key in filter_visible_keys(&candidates, options) {
        let Some(pos) = key.matrix_pos() else { continue };
        visible.push(pos);
        if wanted(pos) {
            pinned.extend(group(&key));
        }
    }
    for &(r, c) in unlock_keys {
        let pos = at(r, c);
        if visible.contains(&pos) {
            continue;
        }
        let hidden = candidates
            .iter()
            .filter(|k| k.matrix_pos() == Some(pos))
            .find_map(|k| Some((group(k)?, k.layout_option)).filter(|(g, _)| !pinned.contains(g)));
        if let Some((index, option)) = hidden {
            shown.insert(index, option as u32);
            pinned.push(index);
        }
    }
    UnlockKeys { missing, options: shown }
}
