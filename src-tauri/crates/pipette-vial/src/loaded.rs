// SPDX-License-Identifier: GPL-2.0-or-later
//! What [`crate::load_keyboard`] and [`crate::load_dummy`] read.

use std::collections::BTreeMap;

use crate::definition::Definition;
use crate::types::{
    AltRepeatKeyEntry, ComboEntry, DynamicEntryCounts, KeyOverrideEntry, TapDanceEntry, UnlockStatus,
};

/// A part of the keyboard that could not be read while the rest was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionWarning {
    /// A command was echoed back. Takes precedence over `PartialLoad`.
    EchoDetected,
    PartialLoad,
}

impl ConnectionWarning {
    /// The translation key.
    pub fn key(self) -> &'static str {
        match self {
            Self::EchoDetected => "warning.echoDetected",
            Self::PartialLoad => "warning.partialLoad",
        }
    }
}

/// The lighting values of the kind the definition names; the others keep
/// their defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lighting {
    pub backlight_brightness: u8,
    pub backlight_effect: u8,
    pub rgblight_brightness: u8,
    pub rgblight_effect: u8,
    pub rgblight_effect_speed: u8,
    pub rgblight_hue: u8,
    pub rgblight_sat: u8,
    /// `None` until VialRGB has answered. Only version 1 is read further.
    pub vialrgb_version: Option<u16>,
    pub vialrgb_max_brightness: u8,
    pub vialrgb_supported: Vec<u16>,
    pub vialrgb_mode: u16,
    pub vialrgb_speed: u8,
    pub vialrgb_hue: u8,
    pub vialrgb_sat: u8,
    /// Capped to `vialrgb_max_brightness`: a keyboard can report more.
    pub vialrgb_val: u8,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            backlight_brightness: 0,
            backlight_effect: 0,
            rgblight_brightness: 0,
            rgblight_effect: 0,
            rgblight_effect_speed: 0,
            rgblight_hue: 0,
            rgblight_sat: 0,
            vialrgb_version: None,
            vialrgb_max_brightness: 255,
            vialrgb_supported: Vec::new(),
            vialrgb_mode: 0,
            vialrgb_speed: 0,
            vialrgb_hue: 0,
            vialrgb_sat: 0,
            vialrgb_val: 0,
        }
    }
}

/// The raw contents of a keyboard: numbers and bytes, no keycode names.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedKeyboard {
    /// True for [`crate::load_dummy`]: no device behind the values.
    pub is_dummy: bool,
    /// `None` without a device.
    pub via_protocol: Option<u16>,
    /// `None` without a device.
    pub vial_protocol: Option<u32>,
    /// `0x0` without a device.
    pub uid: String,
    pub definition: Definition,
    pub layers: u8,
    pub rows: u32,
    pub cols: u32,
    pub encoder_count: u32,
    pub layout_options: u32,
    /// Layer-major then row-major, `layers * rows * cols` keycodes.
    pub keymap: Vec<u16>,
    /// Layer-major, `layers * encoder_count` pairs of clockwise and
    /// counterclockwise keycodes.
    pub encoders: Vec<[u16; 2]>,
    pub macro_count: u8,
    pub macro_buffer_size: u16,
    pub macro_buffer: Vec<u8>,
    pub dynamic_counts: DynamicEntryCounts,
    pub tap_dance_entries: Vec<TapDanceEntry>,
    pub combo_entries: Vec<ComboEntry>,
    pub key_override_entries: Vec<KeyOverrideEntry>,
    pub alt_repeat_key_entries: Vec<AltRepeatKeyEntry>,
    /// In the order the keyboard lists them.
    pub supported_qsids: Vec<u16>,
    /// Trimmed to each setting's width. Empty when any value failed to read.
    pub qmk_settings_values: BTreeMap<u16, Vec<u8>>,
    /// `None` when the status could not be read: nothing may then ask for an
    /// unlock on its own.
    pub unlock_status: Option<UnlockStatus>,
    pub connection_warning: Option<ConnectionWarning>,
    pub lighting: Lighting,
}

impl LoadedKeyboard {
    pub(crate) fn empty(definition: Definition) -> Self {
        Self {
            is_dummy: false,
            via_protocol: None,
            vial_protocol: None,
            uid: crate::constants::EMPTY_UID.to_owned(),
            definition,
            layers: 0,
            rows: 0,
            cols: 0,
            encoder_count: 0,
            layout_options: 0,
            keymap: Vec::new(),
            encoders: Vec::new(),
            macro_count: 0,
            macro_buffer_size: 0,
            macro_buffer: Vec::new(),
            dynamic_counts: DynamicEntryCounts::default(),
            tap_dance_entries: Vec::new(),
            combo_entries: Vec::new(),
            key_override_entries: Vec::new(),
            alt_repeat_key_entries: Vec::new(),
            supported_qsids: Vec::new(),
            qmk_settings_values: BTreeMap::new(),
            unlock_status: None,
            connection_warning: None,
            lighting: Lighting::default(),
        }
    }

    pub fn keycode(&self, layer: u8, row: u32, col: u32) -> Option<u16> {
        if layer >= self.layers || row >= self.rows || col >= self.cols {
            return None;
        }
        let index = (usize::from(layer) * self.rows as usize + row as usize) * self.cols as usize;
        self.keymap.get(index + col as usize).copied()
    }

    pub fn encoder(&self, layer: u8, index: u32) -> Option<[u16; 2]> {
        if layer >= self.layers || index >= self.encoder_count {
            return None;
        }
        let at = usize::from(layer) * self.encoder_count as usize + index as usize;
        self.encoders.get(at).copied()
    }
}
