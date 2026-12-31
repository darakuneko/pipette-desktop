// SPDX-License-Identifier: GPL-2.0-or-later
//! Finding keycodes and what to show for them.

use std::sync::Arc;

use crate::keycode::Keycode;
use crate::serialize::{parenthesized, split_layer_op};
use crate::table::KeycodeTable;

/// What a key cap shows for a name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnapshotLabel {
    pub outer: String,
    pub inner: String,
    pub masked: bool,
}

impl SnapshotLabel {
    fn plain(outer: impl Into<String>) -> Self {
        SnapshotLabel { outer: outer.into(), ..SnapshotLabel::default() }
    }

    fn masked(outer: impl Into<String>, inner: impl Into<String>) -> Self {
        SnapshotLabel { outer: outer.into(), inner: inner.into(), masked: true }
    }
}

/// `(op, layer)` of `MO(1)` and the other ops that only name a layer.
pub(crate) fn split_single_layer_op(text: &str) -> Option<(&str, &str)> {
    let (op, rest) = text.split_once('(')?;
    if !["MO", "DF", "PDF", "TG", "TT", "OSL", "TO"].contains(&op) {
        return None;
    }
    let layer = rest.strip_suffix(')')?;
    let digits = !layer.is_empty() && layer.bytes().all(|b| b.is_ascii_digit());
    digits.then_some((op, layer))
}

/// `(op, layer, inner)` of `LT1(KC_A)`, `LM2(MOD_LSFT)` and the forms without
/// an inner key.
pub(crate) fn split_masked_layer_op(text: &str) -> Option<(&str, &str, Option<&str>)> {
    let (op, layer, rest) = split_layer_op(text)?;
    if rest.is_empty() {
        return Some((op, layer, None));
    }
    parenthesized(rest).map(|inner| (op, layer, Some(inner)))
}

impl KeycodeTable {
    /// Whether the name is a masked keycode around another one.
    pub fn is_mask(&self, qmk_id: &str) -> bool {
        qmk_id.split_once('(').is_some_and(|(outer, _)| self.core.masked.contains(outer))
    }

    /// Whether the name stands for a basic keycode below 0xFF.
    pub fn is_basic(&self, qmk_id: &str) -> bool {
        self.deserialize(qmk_id) < 0x00ff
    }

    /// The listed keycode of a name; `kc` is the empty inner key.
    pub fn find_keycode(&self, qmk_id: &str) -> Option<&Arc<Keycode>> {
        let qmk_id = if qmk_id == "kc" { "KC_NO" } else { qmk_id };
        self.core.by_id.get(qmk_id)
    }

    /// The last listed keycode with exactly this label.
    pub fn find_keycode_by_label(&self, label: &str) -> Option<&Arc<Keycode>> {
        self.core.by_label.get(label)
    }

    /// The keycode of the mask of a masked name, else of the whole name.
    pub fn find_outer_keycode(&self, qmk_id: &str) -> Option<&Arc<Keycode>> {
        match qmk_id.split_once('(') {
            Some((outer, _)) if self.core.masked.contains(outer) => self.find_keycode(outer),
            _ => self.find_keycode(qmk_id),
        }
    }

    /// The keycode inside a masked name, else of the whole name.
    pub fn find_inner_keycode(&self, qmk_id: &str) -> Option<&Arc<Keycode>> {
        let Some((outer, rest)) = qmk_id.split_once('(') else {
            return self.find_keycode(qmk_id);
        };
        if !self.core.masked.contains(outer) {
            return self.find_keycode(qmk_id);
        }
        // The last character is taken to be the closing parenthesis.
        let mut inner = rest.chars();
        inner.next_back();
        self.find_keycode(inner.as_str())
    }

    /// The keycode the macro recorder means by a key name.
    pub fn find_by_recorder_alias(&self, alias: &str) -> Option<&Arc<Keycode>> {
        self.core.recorder.get(alias)
    }

    /// The last made keycode of a name, listed or not.
    pub fn find_by_qmk_id(&self, qmk_id: &str) -> Option<&Arc<Keycode>> {
        self.core.registry.get(qmk_id)
    }

    /// The label of a name, or the name itself.
    pub fn keycode_label(&self, qmk_id: &str) -> String {
        self.find_outer_keycode(qmk_id).map_or_else(|| qmk_id.to_string(), |kc| kc.label.to_string())
    }

    /// A one-line label of a number.
    pub fn code_to_label(&self, code: impl Into<i64>) -> String {
        let qmk_id = self.serialize(code);
        if self.is_mask(&qmk_id) {
            return strip_prefixes(&qmk_id);
        }
        self.keycode_label(&qmk_id).replace('\n', " ")
    }

    /// `"<name>: <tooltip>"`, or the name alone without a tooltip.
    pub fn keycode_tooltip(&self, qmk_id: &str) -> Option<String> {
        self.keycode_tooltip_with(qmk_id, |kc| kc.tooltip.as_ref().map(|t| t.to_string()))
    }

    /// [`Self::keycode_tooltip`] with the text `resolve_text` gives, such as a
    /// translation.
    pub fn keycode_tooltip_with(
        &self,
        qmk_id: &str,
        resolve_text: impl FnOnce(&Keycode) -> Option<String>,
    ) -> Option<String> {
        let kc = self.find_outer_keycode(qmk_id)?;
        Some(match resolve_text(kc).filter(|text| !text.is_empty()) {
            Some(text) => format!("{}: {text}", kc.qmk_id),
            None => kc.qmk_id.to_string(),
        })
    }

    /// The labels of a name, also for layer keycodes that the table's
    /// keyboard does not have.
    pub fn resolve_snapshot_label(&self, qmk_id: &str) -> SnapshotLabel {
        if qmk_id.is_empty() {
            return SnapshotLabel::default();
        }
        let label_of =
            |name: &str| self.find_keycode(name).map_or_else(|| name.to_string(), |kc| kc.label.to_string());
        if let Some(outer) = self.find_outer_keycode(qmk_id) {
            if !self.is_mask(qmk_id) {
                return SnapshotLabel::plain(outer.label.as_ref());
            }
            let label = &outer.label;
            let outer = label.strip_suffix("\n(kc)").or_else(|| label.strip_suffix("(kc)")).unwrap_or(label);
            let inner = self.find_inner_keycode(qmk_id).map_or_else(String::new, |kc| kc.label.to_string());
            return SnapshotLabel::masked(outer, inner);
        }
        if let Some((op, layer, inner)) = split_masked_layer_op(qmk_id) {
            let outer = format!("{op} {layer}");
            return match inner {
                Some(inner) => SnapshotLabel::masked(outer, label_of(inner)),
                None => SnapshotLabel::plain(outer),
            };
        }
        if let Some((op, layer)) = split_single_layer_op(qmk_id) {
            return SnapshotLabel::plain(format!("{op}({layer})"));
        }
        let wrapped = qmk_id
            .split_once('(')
            .filter(|(op, _)| !op.is_empty())
            .and_then(|(op, rest)| rest.strip_suffix(')').map(|inner| (op, inner)));
        match wrapped {
            Some((op, inner)) => SnapshotLabel::masked(op, label_of(inner)),
            None => SnapshotLabel::plain(qmk_id),
        }
    }
}

/// Drops every `KC_`, `QK_`, `RGB_` and `BL_`, in one pass from the left.
fn strip_prefixes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let prefix = ["KC_", "QK_", "RGB_", "BL_"].into_iter().find(|prefix| rest.starts_with(prefix));
        match prefix {
            Some(prefix) => rest = &rest[prefix.len()..],
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    out
}
