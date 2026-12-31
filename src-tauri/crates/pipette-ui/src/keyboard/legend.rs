// SPDX-License-Identifier: GPL-2.0-or-later
//! The text a key shows for its keycode, as KeyWidget and EncoderWidget
//! derive it.

use gpui_kit::SharedString;
use pipette_keycodes::KeycodeTable;

/// The legend of a key or encoder direction. Lines are separated by `\n`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyLegend {
    /// The whole legend, or the hold part of a tap/hold key.
    pub outer: SharedString,
    /// The tap part of a tap/hold key.
    pub inner: SharedString,
    /// Whether the key is drawn with an inner rectangle.
    pub masked: bool,
}

/// The label an active key label layout gives a keycode, if it changes it.
fn remap_display(
    table: &KeycodeTable,
    qmk_id: &str,
    remap: Option<&dyn Fn(&str) -> String>,
) -> Option<String> {
    let remapped = remap?(qmk_id);
    (remapped != qmk_id).then(|| table.keycode_label(&remapped))
}

/// The `(kc)` placeholder of a mask's label, with the newline before it.
fn without_placeholder(label: &str) -> &str {
    label.strip_suffix("(kc)").map_or(label, |rest| rest.strip_suffix('\n').unwrap_or(rest))
}

impl KeyLegend {
    /// A legend that is not split into two parts.
    pub fn plain(label: impl Into<SharedString>) -> Self {
        Self { outer: label.into(), inner: SharedString::default(), masked: false }
    }

    /// The legend of a key showing `keycode`, which carries the remap of the
    /// whole keycode already. `remap` is applied to the tap part of a
    /// tap/hold key, and `mask_keycode` replaces that part.
    pub fn key(
        table: &KeycodeTable,
        keycode: &str,
        mask_keycode: Option<&str>,
        remap: Option<&dyn Fn(&str) -> String>,
    ) -> Self {
        if !table.is_mask(keycode) {
            return Self::plain(table.keycode_label(keycode));
        }
        let outer_id = table.find_outer_keycode(keycode).map_or(keycode, |kc| &kc.qmk_id);
        let outer = table.keycode_label(outer_id);
        let inner_id = table.find_inner_keycode(keycode).map_or("", |kc| &kc.qmk_id);
        let inner = match mask_keycode {
            Some(mask) => table.keycode_label(mask),
            None => remap_display(table, inner_id, remap).unwrap_or_else(|| table.keycode_label(inner_id)),
        };
        Self { outer: without_placeholder(&outer).to_owned().into(), inner: inner.into(), masked: true }
    }

    /// The legend of an encoder direction showing `keycode`. A tap/hold
    /// keycode shows the first line of each part.
    pub fn encoder(table: &KeycodeTable, keycode: &str) -> Self {
        let label = table.keycode_label(keycode);
        if !table.is_mask(keycode) {
            return Self::plain(label);
        }
        let first = |text: &str| SharedString::from(text.split('\n').next().unwrap_or_default().to_owned());
        let inner_id = table.find_inner_keycode(keycode).map_or("", |kc| &kc.qmk_id);
        Self { outer: first(&label), inner: first(&table.keycode_label(inner_id)), masked: true }
    }

    /// The legend as one line, for assistive technology.
    pub fn spoken(&self) -> String {
        let words = self.outer.split('\n').chain(self.inner.split('\n'));
        words.filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
    }
}
