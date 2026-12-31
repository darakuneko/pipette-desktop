// SPDX-License-Identifier: GPL-2.0-or-later
//! Keycode names typed into a JSON editor.

use pipette_keycodes::{KeycodeTable, is_keycode_number};

/// Whether `name` is a keycode: a known name, or an expression with a keycode
/// value. A text that names nothing reads as no key, which is taken only when
/// it says so.
pub fn is_valid_keycode(name: &str, table: &KeycodeTable) -> bool {
    let code = table.deserialize(name);
    is_keycode_number(code) && (table.serialize(code) == name || code != 0 || name == "KC_NO")
}
