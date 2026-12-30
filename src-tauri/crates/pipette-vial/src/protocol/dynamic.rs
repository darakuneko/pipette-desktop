// SPDX-License-Identifier: GPL-2.0-or-later
//! Tap dance, combo, key override and alt repeat key entries.

use pipette_protocol::{
    CMD_VIA_VIAL_PREFIX, CMD_VIAL_DYNAMIC_ENTRY_OP, DYNAMIC_VIAL_ALT_REPEAT_KEY_GET,
    DYNAMIC_VIAL_ALT_REPEAT_KEY_SET, DYNAMIC_VIAL_COMBO_GET, DYNAMIC_VIAL_COMBO_SET,
    DYNAMIC_VIAL_GET_NUMBER_OF_ENTRIES, DYNAMIC_VIAL_KEY_OVERRIDE_GET, DYNAMIC_VIAL_KEY_OVERRIDE_SET,
    DYNAMIC_VIAL_TAP_DANCE_GET, DYNAMIC_VIAL_TAP_DANCE_SET, MSG_LEN, Report,
};

use super::{Protocol, le16};
use crate::error::ProtocolError;
use crate::transport::Transport;
use crate::types::{AltRepeatKeyEntry, ComboEntry, DynamicEntryCounts, KeyOverrideEntry, TapDanceEntry};

const KEY_OVERRIDE_ENABLED: u8 = 0x80;
const KEY_OVERRIDE_OPTIONS: u8 = 0x7f;
const ALT_REPEAT_ENABLED: u8 = 0x08;
const ALT_REPEAT_OPTIONS: u8 = 0x07;

/// The five little-endian words of a tap dance or combo, after the status.
fn words(response: &Report) -> [u16; 5] {
    std::array::from_fn(|i| le16(response, 1 + i * 2))
}

impl<T: Transport> Protocol<T> {
    /// The response of a get, whose status byte 0 must be 0.
    fn get_entry(&self, op: u8, index: u8, kind: &'static str) -> Result<Report, ProtocolError> {
        let response = self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_DYNAMIC_ENTRY_OP, op, index])?;
        if response[0] != 0 {
            return Err(ProtocolError::DynamicEntry { kind, index });
        }
        Ok(response)
    }

    fn set_entry(&self, op: u8, index: u8, data: &[u8]) -> Result<(), ProtocolError> {
        let mut packet = vec![CMD_VIA_VIAL_PREFIX, CMD_VIAL_DYNAMIC_ENTRY_OP, op, index];
        packet.extend_from_slice(data);
        self.request(&packet)?;
        Ok(())
    }

    /// The counts carry no status byte; the feature flags are the last byte.
    pub fn get_dynamic_entry_count(&self) -> Result<DynamicEntryCounts, ProtocolError> {
        let response = self.request_with_echo_retry(&[
            CMD_VIA_VIAL_PREFIX,
            CMD_VIAL_DYNAMIC_ENTRY_OP,
            DYNAMIC_VIAL_GET_NUMBER_OF_ENTRIES,
        ])?;
        Ok(DynamicEntryCounts {
            tap_dance: response[0],
            combo: response[1],
            key_override: response[2],
            alt_repeat_key: response[3],
            feature_flags: response[MSG_LEN - 1],
        })
    }

    pub fn get_tap_dance(&self, index: u8) -> Result<TapDanceEntry, ProtocolError> {
        let response = self.get_entry(DYNAMIC_VIAL_TAP_DANCE_GET, index, "tap dance")?;
        let [on_tap, on_hold, on_double_tap, on_tap_hold, tapping_term] = words(&response);
        Ok(TapDanceEntry { on_tap, on_hold, on_double_tap, on_tap_hold, tapping_term })
    }

    pub fn set_tap_dance(&self, index: u8, entry: &TapDanceEntry) -> Result<(), ProtocolError> {
        let data = [entry.on_tap, entry.on_hold, entry.on_double_tap, entry.on_tap_hold, entry.tapping_term]
            .map(u16::to_le_bytes)
            .concat();
        self.set_entry(DYNAMIC_VIAL_TAP_DANCE_SET, index, &data)
    }

    pub fn get_combo(&self, index: u8) -> Result<ComboEntry, ProtocolError> {
        let response = self.get_entry(DYNAMIC_VIAL_COMBO_GET, index, "combo")?;
        let [key1, key2, key3, key4, output] = words(&response);
        Ok(ComboEntry { key1, key2, key3, key4, output })
    }

    pub fn set_combo(&self, index: u8, entry: &ComboEntry) -> Result<(), ProtocolError> {
        let data =
            [entry.key1, entry.key2, entry.key3, entry.key4, entry.output].map(u16::to_le_bytes).concat();
        self.set_entry(DYNAMIC_VIAL_COMBO_SET, index, &data)
    }

    pub fn get_key_override(&self, index: u8) -> Result<KeyOverrideEntry, ProtocolError> {
        let response = self.get_entry(DYNAMIC_VIAL_KEY_OVERRIDE_GET, index, "key override")?;
        Ok(KeyOverrideEntry {
            trigger_key: le16(&response, 1),
            replacement_key: le16(&response, 3),
            layers: le16(&response, 5),
            trigger_mods: response[7],
            negative_mods: response[8],
            suppressed_mods: response[9],
            options: response[10] & KEY_OVERRIDE_OPTIONS,
            enabled: response[10] & KEY_OVERRIDE_ENABLED != 0,
        })
    }

    pub fn set_key_override(&self, index: u8, entry: &KeyOverrideEntry) -> Result<(), ProtocolError> {
        let mut data =
            [entry.trigger_key, entry.replacement_key, entry.layers].map(u16::to_le_bytes).concat();
        let enabled = if entry.enabled { KEY_OVERRIDE_ENABLED } else { 0 };
        data.extend_from_slice(&[
            entry.trigger_mods,
            entry.negative_mods,
            entry.suppressed_mods,
            (entry.options & KEY_OVERRIDE_OPTIONS) | enabled,
        ]);
        self.set_entry(DYNAMIC_VIAL_KEY_OVERRIDE_SET, index, &data)
    }

    pub fn get_alt_repeat_key(&self, index: u8) -> Result<AltRepeatKeyEntry, ProtocolError> {
        let response = self.get_entry(DYNAMIC_VIAL_ALT_REPEAT_KEY_GET, index, "alt repeat key")?;
        Ok(AltRepeatKeyEntry {
            last_key: le16(&response, 1),
            alt_key: le16(&response, 3),
            allowed_mods: response[5],
            options: response[6] & ALT_REPEAT_OPTIONS,
            enabled: response[6] & ALT_REPEAT_ENABLED != 0,
        })
    }

    pub fn set_alt_repeat_key(&self, index: u8, entry: &AltRepeatKeyEntry) -> Result<(), ProtocolError> {
        let mut data = [entry.last_key, entry.alt_key].map(u16::to_le_bytes).concat();
        let enabled = if entry.enabled { ALT_REPEAT_ENABLED } else { 0 };
        data.extend_from_slice(&[entry.allowed_mods, (entry.options & ALT_REPEAT_OPTIONS) | enabled]);
        self.set_entry(DYNAMIC_VIAL_ALT_REPEAT_KEY_SET, index, &data)
    }
}
