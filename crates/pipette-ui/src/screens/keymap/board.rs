// SPDX-License-Identifier: GPL-2.0-or-later
//! What the keyboard drawing gets from the keyboard: its keys with the chosen
//! layout options and the legends of one layer, under the Key Label in use
//! (`use-layer-keycodes.ts`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::SharedString;
use pipette_session::Keyboard;

use crate::keyboard::{KeyLegend, KeyboardProps, Slot};
use crate::state::{LabelPack, drawn_keys, session_slot};

/// The legend of `keycode` and whether the Key Label changes it, on the key
/// itself or on its tap part.
fn legend(keyboard: &Keyboard, slot: Slot, keycode: u16, pack: Option<&LabelPack>) -> (KeyLegend, bool) {
    let table = &keyboard.table;
    let qmk_id = table.serialize(i64::from(keycode));
    let remap = |id: &str| pack.map_or_else(|| id.to_owned(), |p| p.labels.remap(id).to_owned());
    let changed = |id: &str| remap(id) != id;
    let remapped = changed(&qmk_id)
        || (table.is_mask(&qmk_id)
            && table.find_inner_keycode(&qmk_id).is_some_and(|inner| changed(&inner.qmk_id)));
    let shown = remap(&qmk_id);
    let legend = match slot {
        Slot::Key(_) => KeyLegend::key(table, &shown, None, Some(&remap)),
        Slot::Encoder(_) => KeyLegend::encoder(table, &shown),
    };
    (legend, remapped)
}

/// The keyboard's `layer` as drawn at `scale`. `kept` is a key that keeps the
/// legend of another layer.
pub(super) fn layer_props(
    keyboard: &Keyboard,
    layer: u8,
    kept: Option<(Slot, u8)>,
    pack: Option<&LabelPack>,
    scale: f64,
    label: SharedString,
) -> KeyboardProps {
    let keys: Arc<[_]> = drawn_keys(keyboard).into();
    let mut legends = HashMap::new();
    let mut remapped = HashSet::new();
    for slot in keys.iter().filter_map(Slot::of) {
        let layer = kept.filter(|(own, _)| *own == slot).map_or(layer, |(_, own)| own);
        let keycode = session_slot(slot)
            .and_then(|slot| keyboard.keycode_of(layer, slot))
            .and_then(|code| u16::try_from(code).ok())
            .unwrap_or(0);
        let (text, changed) = legend(keyboard, slot, keycode, pack);
        legends.insert(slot, text);
        if changed {
            remapped.insert(slot);
        }
    }
    let mut props = KeyboardProps { keys, legends: Arc::new(legends), scale, ..KeyboardProps::default() };
    props.marks.remapped = Arc::new(remapped);
    props.options.label = label;
    props.options.simulated = pack.is_some_and(|p| p.writable().is_some());
    props
}
