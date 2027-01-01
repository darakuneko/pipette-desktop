// SPDX-License-Identifier: GPL-2.0-or-later
//! The values the commands read and write. They serialize with the field
//! names of `src/shared/types/protocol.ts`.

use serde::{Deserialize, Serialize};

/// Answer to CMD_VIAL_GET_KEYBOARD_ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardId {
    pub vial_protocol: u32,
    /// `0x` and 16 lowercase hex digits.
    pub uid: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TapDanceEntry {
    pub on_tap: u16,
    pub on_hold: u16,
    pub on_double_tap: u16,
    pub on_tap_hold: u16,
    pub tapping_term: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComboEntry {
    pub key1: u16,
    pub key2: u16,
    pub key3: u16,
    pub key4: u16,
    pub output: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyOverrideEntry {
    pub trigger_key: u16,
    pub replacement_key: u16,
    pub layers: u16,
    pub trigger_mods: u8,
    pub negative_mods: u8,
    pub suppressed_mods: u8,
    /// Bits 0-6 of the options byte; bit 7 is `enabled`.
    pub options: u8,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AltRepeatKeyEntry {
    pub last_key: u16,
    pub alt_key: u16,
    pub allowed_mods: u8,
    /// Bits 0-2 of the options byte; bit 3 is `enabled`.
    pub options: u8,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicEntryCounts {
    pub tap_dance: u8,
    pub combo: u8,
    pub key_override: u8,
    pub alt_repeat_key: u8,
    /// Bit 0 = caps word, bit 1 = layer lock.
    pub feature_flags: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockStatus {
    pub unlocked: bool,
    pub in_progress: bool,
    /// The (row, col) positions to hold to unlock.
    pub keys: Vec<(u8, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VialRgbInfo {
    pub version: u16,
    pub max_brightness: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VialRgbMode {
    pub mode: u16,
    pub speed: u8,
    pub hue: u8,
    pub sat: u8,
    pub val: u8,
}
