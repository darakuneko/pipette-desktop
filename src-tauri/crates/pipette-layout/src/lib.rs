// SPDX-License-Identifier: GPL-2.0-or-later
//! Keyboard definitions, KLE (Keyboard Layout Editor) parsing, layout
//! options and the geometry the keyboard drawing is built from.
//!
//! Coordinates are f64, as in JavaScript. A key's matrix or encoder position
//! is typed ([`KeyPosition`]); its layout index and option stay f64, NaN when
//! their label does not hold numbers.

pub mod definition;
pub mod ergonomics;
pub mod filter;
pub mod geometry;
pub mod hit;
mod js;
pub mod key_labels;
pub mod layout_options;
pub mod matrix_state;
pub mod matrix_wires;
pub mod parser;
pub mod pos_key;
pub mod rect_union;
pub mod rotate;
pub mod types;

pub use definition::{
    CustomKeycode, DefinitionLayout, KeyboardDefinition, encoder_indices, parse_definition_layout,
};
pub use filter::{filter_visible_keys, has_secondary_rect, reposition_layout_keys, visible_keys};
pub use layout_options::{
    LayoutLabel, LayoutOption, LayoutOptionValues, decode_layout_options, option_bits, pack_layout_options,
    parse_layout_labels, unpack_layout_options,
};
pub use parser::{KleError, MAX_GEOMETRY, MAX_KEYS, parse_kle};
pub use pos_key::{encoder_pos_key, pos_key};
pub use rotate::rotate_point;
pub use types::{EncoderPos, KeyPosition, KeyboardLayout, KleKey, MatrixPos};
