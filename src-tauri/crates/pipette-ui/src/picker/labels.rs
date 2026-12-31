// SPDX-License-Identifier: GPL-2.0-or-later
//! What a tile says: the labels of the active Key Label pack
//! (src/renderer/hooks/useKeyboardLayout.ts, KeycodeGrid.tsx) and the
//! keycode descriptions in the language in use (keycode-tooltip-text.ts).

use std::collections::HashMap;

use pipette_i18n::{Args, Catalog};
use pipette_keycodes::{Keycode, KeycodeTable, TooltipValue};

/// The legends of a Key Label pack. The default changes none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyLabels {
    /// Labels of whole masked keycodes such as `LALT(KC_L)`.
    pub composite: HashMap<String, String>,
    /// Labels of basic keycodes.
    pub map: HashMap<String, String>,
}

impl KeyLabels {
    /// The pack's text for a name, or the name itself (`remapLabel`).
    pub fn remap<'a>(&'a self, qmk_id: &'a str) -> &'a str {
        self.composite.get(qmk_id).or_else(|| self.map.get(qmk_id)).map_or(qmk_id, String::as_str)
    }

    /// The label the pack shows for a name, when it changes it
    /// (`getRemapDisplayLabel`). A pack text that names a keycode shows that
    /// keycode's label.
    pub fn display(&self, table: &KeycodeTable, qmk_id: &str) -> Option<String> {
        let remapped = self.remap(qmk_id);
        (remapped != qmk_id).then(|| table.keycode_label(remapped))
    }
}

/// The base and shifted legends of a split tile from a pack's label
/// (`getSplitRemapProps`).
pub fn split_display(display: &str) -> (String, Option<String>) {
    let mut lines = display.split('\n');
    let first = lines.next().unwrap_or_default().to_owned();
    match lines.next() {
        Some(second) => (second.to_owned(), Some(first)),
        None => (first, None),
    }
}

/// The description of a keycode in the catalog's language, the English one
/// where the language has none.
pub fn tooltip_text(catalog: &Catalog, keycode: &Keycode) -> Option<String> {
    let Some(key) = keycode.tooltip_key.as_deref() else {
        return keycode.tooltip.as_ref().map(ToString::to_string);
    };
    let mut args = Args::new();
    for (name, value) in &keycode.tooltip_params {
        match value {
            TooltipValue::Int(value) => args.set(*name, *value as f64),
            TooltipValue::Text(value) => args.set(*name, *value),
        }
    }
    if let Some(tooltip) = keycode.tooltip.as_deref() {
        args.set("defaultValue", tooltip);
    }
    Some(catalog.t(key, &args))
}
