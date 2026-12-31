// SPDX-License-Identifier: GPL-2.0-or-later
//! Vial keycodes: the names, numbers and labels of both protocol versions,
//! the keycodes a connected keyboard adds, and what is built on them.
//!
//! A [`KeycodeTable`] holds everything that depends on the protocol and the
//! keyboard. It does not change after it is built, so it can be shared in an
//! `Arc` and replaced when a keyboard connects.
//!
//! Keycode numbers are `i64`: protocol 5 has stand-in numbers above 16 bits,
//! and a typed expression can give any number. The bit operations on them
//! work on the low 32 bits, as JavaScript's do.
//!
//! # Which table to use
//!
//! A table only has the names of its own keyboard: without one, the number of
//! a macro, a tap dance or a custom keycode has no name. Exports from the Data
//! dialog need those names, also for a keyboard that is not connected. Keep
//! the last keyboard's table after it disconnects, or build one with
//! [`KeycodeTable::for_keyboard`] from a snapshot's own layers, macro count
//! and custom keycodes.
//!
//! A stored key can name a layer above the keyboard's layer count. Take its
//! label from [`KeycodeTable::resolve_snapshot_label`], which does not need
//! the keycode to be listed.

mod any_keycode;
mod classify;
mod convert;
mod data;
mod keycode;
mod keymap_apply;
mod layout_parse;
mod lookup;
mod masks;
mod protocol;
mod range;
mod serialize;
mod table;
mod tooltip_key;

// The unit tests share the fixture helpers of the integration tests.
#[cfg(test)]
extern crate self as pipette_keycodes;

pub use classify::{KeycodeGroup, LayerOpKind, LayerOpTarget, get_layer_op_target, keycode_group};
pub use convert::{convert_keycode, is_known_vial_protocol, keycodes_differ};
pub use keycode::{Category, Keycode, TooltipValue};
pub use keymap_apply::{KeymapRewriteTable, build_keymap_rewrite_table, rewrite_numeric_keycode};
pub use layout_parse::{ParsedLayoutEntry, first_code_point, forward_map, parse_layout_entry, reverse_map};
pub use lookup::SnapshotLabel;
pub use masks::{
    build_mod_mask_keycode, extract_basic_key, extract_lt_layer, extract_mod_mask, get_tap_dance_index,
    is_mod_mask_keycode, is_modifiable_keycode, is_tap_dance_keycode,
};
pub use range::{is_keycode_number, is_keycode_value, is_macro_keycode_number};
pub use serialize::RESET_KEYCODE;
pub use table::{CustomKeycode, KeyboardContext, KeycodeTable, UnknownKeycode};
pub use tooltip_key::{KEYCODE_TOOLTIP_NS, keycode_tooltip_key, sanitize_qmk_id_for_key};
