// SPDX-License-Identifier: GPL-2.0-or-later
// KLE (Keyboard Layout Editor) types, based on
// https://github.com/ijprest/kle-serial

use crate::pos_key::{encoder_pos_key, pos_key};

/// A switch in the matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MatrixPos {
    pub row: u32,
    pub col: u32,
}

impl MatrixPos {
    pub fn new(row: u32, col: u32) -> Self {
        Self { row, col }
    }

    /// The "row,col" string finger assignment overrides are stored under.
    pub fn pos_key(self) -> String {
        pos_key(self.row, self.col)
    }
}

/// One direction of an encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EncoderPos {
    pub index: u32,
    /// 0 = CW, 1 = CCW.
    pub direction: u8,
}

impl EncoderPos {
    pub fn new(index: u32, direction: u8) -> Self {
        Self { index, direction }
    }

    /// The position as "index,direction".
    pub fn pos_key(self) -> String {
        encoder_pos_key(self.index, self.direction)
    }
}

/// What a key shows the keycode of. The position is `None` when its label
/// does not name one (not numbers, negative or too large, or an encoder
/// direction other than 0 and 1); such a key is drawn but has no keycode. A
/// key marked as an encoder whose label is unusable is `Switch(None)`. A key
/// that is not marked and has no "row,col" label is at (0, 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyPosition {
    Switch(Option<MatrixPos>),
    Encoder(Option<EncoderPos>),
}

/// A single key in a KLE layout. Positions and sizes are in key units.
#[derive(Debug, Clone, PartialEq)]
pub struct KleKey {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub x2: f64,
    pub y2: f64,
    pub width2: f64,
    pub height2: f64,
    /// Degrees, clockwise, around (`rotation_x`, `rotation_y`).
    pub rotation: f64,
    pub rotation_x: f64,
    pub rotation_y: f64,
    pub color: String,
    /// The labels in their 12 canonical positions.
    pub labels: [Option<String>; 12],
    pub text_color: [Option<String>; 12],
    pub text_size: [Option<f64>; 12],
    pub position: KeyPosition,
    /// -1 when the key does not belong to a layout option.
    pub layout_index: f64,
    pub layout_option: f64,
    pub decal: bool,
    pub nub: bool,
    pub stepped: bool,
    pub ghost: bool,
}

impl KleKey {
    /// Whether the key is one direction of an encoder.
    pub fn is_encoder(&self) -> bool {
        matches!(self.position, KeyPosition::Encoder(_))
    }

    /// The switch of a key that is not an encoder.
    pub fn matrix_pos(&self) -> Option<MatrixPos> {
        match self.position {
            KeyPosition::Switch(pos) => pos,
            KeyPosition::Encoder(_) => None,
        }
    }

    /// The encoder direction of an encoder key.
    pub fn encoder_pos(&self) -> Option<EncoderPos> {
        match self.position {
            KeyPosition::Encoder(pos) => pos,
            KeyPosition::Switch(_) => None,
        }
    }
}

impl Default for KleKey {
    /// A 1u key at the origin that is no encoder and has no layout option.
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
            x2: 0.0,
            y2: 0.0,
            width2: 1.0,
            height2: 1.0,
            rotation: 0.0,
            rotation_x: 0.0,
            rotation_y: 0.0,
            color: "#cccccc".to_owned(),
            labels: Default::default(),
            text_color: Default::default(),
            text_size: [None; 12],
            position: KeyPosition::Switch(Some(MatrixPos::new(0, 0))),
            layout_index: -1.0,
            layout_option: -1.0,
            decal: false,
            nub: false,
            stepped: false,
            ghost: false,
        }
    }
}

/// Parsed keyboard layout from KLE data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyboardLayout {
    pub keys: Vec<KleKey>,
}
