// SPDX-License-Identifier: GPL-2.0-or-later
//! Keycodes between the QMK ids MCP clients read and write and the numbers
//! the keyboard holds, and the dynamic entries as the tools show them.

use pipette_keycodes::KeycodeTable;
use pipette_vial::{AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, TapDanceEntry};
use serde_json::{Value, json};

use crate::Result;

/// The keycode of the QMK id `id`. An id the keycode tables cannot read is
/// refused (the any-keycode parser would read it as KC_NO).
pub(crate) fn parse_keycode(id: Option<&Value>, table: &KeycodeTable, what: &str) -> Result<u16> {
    let Some(id) = id.and_then(Value::as_str).filter(|id| !id.trim().is_empty()) else {
        return Err(format!("{what} must be a QMK id such as KC_A"));
    };
    let trimmed = id.trim();
    let code = table.deserialize(trimmed);
    u16::try_from(code)
        .ok()
        .filter(|&code| code != 0 || matches!(trimmed, "KC_NO" | "XXXXXXX"))
        .ok_or_else(|| format!("{what}: {id} is not a keycode Pipette knows"))
}

pub(crate) fn qmk_id(table: &KeycodeTable, code: impl Into<i64>) -> String {
    table.serialize(code)
}

pub(crate) fn tap_dance_view(e: &TapDanceEntry, table: &KeycodeTable) -> Value {
    json!({
        "onTap": qmk_id(table, e.on_tap),
        "onHold": qmk_id(table, e.on_hold),
        "onDoubleTap": qmk_id(table, e.on_double_tap),
        "onTapHold": qmk_id(table, e.on_tap_hold),
        "tappingTerm": e.tapping_term,
    })
}

pub(crate) fn combo_view(e: &ComboEntry, table: &KeycodeTable) -> Value {
    let keys: Vec<String> =
        [e.key1, e.key2, e.key3, e.key4].into_iter().filter(|&k| k != 0).map(|k| qmk_id(table, k)).collect();
    json!({ "keys": keys, "output": qmk_id(table, e.output) })
}

pub(crate) fn key_override_view(e: &KeyOverrideEntry, table: &KeycodeTable) -> Value {
    json!({
        "enabled": e.enabled,
        "triggerKey": qmk_id(table, e.trigger_key),
        "replacementKey": qmk_id(table, e.replacement_key),
        "layers": e.layers,
        "triggerMods": e.trigger_mods,
        "negativeMods": e.negative_mods,
        "suppressedMods": e.suppressed_mods,
        "options": e.options,
    })
}

pub(crate) fn alt_repeat_key_view(e: &AltRepeatKeyEntry, table: &KeycodeTable) -> Value {
    json!({
        "enabled": e.enabled,
        "lastKey": qmk_id(table, e.last_key),
        "altKey": qmk_id(table, e.alt_key),
        "allowedMods": e.allowed_mods,
        "options": e.options,
    })
}
