// SPDX-License-Identifier: GPL-2.0-or-later
//! QMK lighting values and VialRGB.

use std::collections::HashSet;

use pipette_protocol::{
    CMD_VIA_LIGHTING_GET_VALUE, CMD_VIA_LIGHTING_SAVE, CMD_VIA_LIGHTING_SET_VALUE, VIALRGB_GET_INFO,
    VIALRGB_GET_MODE, VIALRGB_GET_SUPPORTED, VIALRGB_SET_MODE,
};

use super::{Protocol, le16};
use crate::error::ProtocolError;
use crate::transport::Transport;
use crate::types::{VialRgbInfo, VialRgbMode};

/// Ends a page of supported effects.
const EFFECT_END: u16 = 0xffff;

impl<T: Transport> Protocol<T> {
    /// The response of the lighting value request from byte 2.
    pub fn get_lighting_value(&self, id: u8) -> Result<Vec<u8>, ProtocolError> {
        Ok(self.request(&[CMD_VIA_LIGHTING_GET_VALUE, id])?[2..].to_vec())
    }

    /// Arguments past the end of the report are dropped.
    pub fn set_lighting_value(&self, id: u8, args: &[u8]) -> Result<(), ProtocolError> {
        let mut packet = vec![CMD_VIA_LIGHTING_SET_VALUE, id];
        packet.extend_from_slice(args);
        self.request(&packet)?;
        Ok(())
    }

    /// Saves the lighting settings to EEPROM.
    pub fn save_lighting(&self) -> Result<(), ProtocolError> {
        self.request(&[CMD_VIA_LIGHTING_SAVE])?;
        Ok(())
    }

    pub fn get_vialrgb_info(&self) -> Result<VialRgbInfo, ProtocolError> {
        let response = self.request(&[CMD_VIA_LIGHTING_GET_VALUE, VIALRGB_GET_INFO])?;
        Ok(VialRgbInfo { version: le16(&response, 2), max_brightness: response[4] })
    }

    pub fn get_vialrgb_mode(&self) -> Result<VialRgbMode, ProtocolError> {
        let response = self.request(&[CMD_VIA_LIGHTING_GET_VALUE, VIALRGB_GET_MODE])?;
        Ok(VialRgbMode {
            mode: le16(&response, 2),
            speed: response[4],
            hue: response[5],
            sat: response[6],
            val: response[7],
        })
    }

    /// The supported effect ids, effect 0 first and then in the order they
    /// arrive. Each page lists ids above the largest one seen so far; reading
    /// stops at 0xFFFF or at a page that does not raise it.
    pub fn get_vialrgb_supported(&self) -> Result<Vec<u16>, ProtocolError> {
        let mut supported = vec![0];
        let mut seen = HashSet::from([0]);
        let mut max_effect: u16 = 0;
        while max_effect < EFFECT_END {
            let previous = max_effect;
            let [low, high] = max_effect.to_le_bytes();
            let response = self.request(&[CMD_VIA_LIGHTING_GET_VALUE, VIALRGB_GET_SUPPORTED, low, high])?;
            for pair in response[2..].chunks_exact(2) {
                let effect = u16::from_le_bytes([pair[0], pair[1]]);
                if effect != EFFECT_END && seen.insert(effect) {
                    supported.push(effect);
                }
                max_effect = max_effect.max(effect);
            }
            if max_effect == previous {
                break;
            }
        }
        Ok(supported)
    }

    pub fn set_vialrgb_mode(
        &self,
        mode: u16,
        speed: u8,
        hue: u8,
        sat: u8,
        val: u8,
    ) -> Result<(), ProtocolError> {
        let [low, high] = mode.to_le_bytes();
        self.request(&[CMD_VIA_LIGHTING_SET_VALUE, VIALRGB_SET_MODE, low, high, speed, hue, sat, val])?;
        Ok(())
    }
}
