// SPDX-License-Identifier: GPL-2.0-or-later
//! The names of a `.vil` file in vial-gui's format. vial-gui does not know
//! every name Pipette has, and reads one it does not know as KC_NO, so those
//! keycodes are written in hexadecimal.

use pipette_keycodes::{KeycodeTable, is_known_vial_protocol};

include!("../data/vial_gui_names.rs");

/// The text of `code` that vial-gui reads as `code`. A stand-in above 16 bits
/// keeps its name: vial-gui has no number for it and stops loading a file on
/// one. So does every key of an unknown protocol, which does not say which key
/// a number is.
pub fn vial_gui_name(code: i64, table: &KeycodeTable) -> String {
    if !is_known_vial_protocol(Some(table.protocol())) {
        return table.serialize(code);
    }
    let unknown = if table.protocol() == 6 { UNKNOWN_V6 } else { UNKNOWN_V5 };
    let found = u32::try_from(code).ok().is_some_and(|code| {
        let after = unknown.partition_point(|&(low, _)| low <= code);
        after.checked_sub(1).is_some_and(|i| code <= unknown[i].1)
    });
    if found { format!("0x{code:x}") } else { table.serialize(code) }
}
