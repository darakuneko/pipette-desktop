// SPDX-License-Identifier: GPL-2.0-or-later
//! Identity, definition, encoders and the unlock commands.

use pipette_protocol::{
    CMD_VIA_VIAL_PREFIX, CMD_VIAL_GET_DEFINITION, CMD_VIAL_GET_ENCODER, CMD_VIAL_GET_KEYBOARD_ID,
    CMD_VIAL_GET_SIZE, CMD_VIAL_GET_UNLOCK_STATUS, CMD_VIAL_LOCK, CMD_VIAL_SET_ENCODER, CMD_VIAL_UNLOCK_POLL,
    CMD_VIAL_UNLOCK_START, MSG_LEN, Report,
};

use super::{Protocol, be16};
use crate::definition::{Definition, DefinitionError, MAX_COMPRESSED_SIZE, decompress_definition};
use crate::error::ProtocolError;
use crate::transport::Transport;
use crate::types::{KeyboardId, UnlockStatus};

/// (row, col) slots of the unlock status response; 0xFF marks an unused one.
const UNLOCK_KEY_SLOTS: usize = 15;
const UNUSED_SLOT: u8 = 0xff;

impl<T: Transport> Protocol<T> {
    pub fn get_keyboard_id(&self) -> Result<KeyboardId, ProtocolError> {
        let response = self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_GET_KEYBOARD_ID])?;
        let mut vial_protocol = [0; 4];
        vial_protocol.copy_from_slice(&response[..4]);
        let mut uid = [0; 8];
        uid.copy_from_slice(&response[4..12]);
        Ok(KeyboardId {
            vial_protocol: u32::from_le_bytes(vial_protocol),
            uid: format!("0x{:016x}", u64::from_le_bytes(uid)),
        })
    }

    /// Size of the compressed definition in bytes.
    pub fn get_definition_size(&self) -> Result<u32, ProtocolError> {
        let response = self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_GET_SIZE])?;
        Ok(u32::from_le_bytes([response[0], response[1], response[2], response[3]]))
    }

    /// The compressed definition, one 32-byte block per request.
    pub fn get_definition_raw(&self, size: u32) -> Result<Vec<u8>, ProtocolError> {
        let mut data = Vec::new();
        for block in 0..size.div_ceil(MSG_LEN as u32) {
            let mut packet = [CMD_VIA_VIAL_PREFIX, CMD_VIAL_GET_DEFINITION, 0, 0, 0, 0];
            packet[2..].copy_from_slice(&block.to_le_bytes());
            let response = self.request(&packet)?;
            let remaining = size as usize - data.len();
            data.extend_from_slice(&response[..remaining.min(MSG_LEN)]);
        }
        Ok(data)
    }

    /// Reads, decompresses and parses the definition. A size past
    /// MAX_COMPRESSED_SIZE fails without reading the blocks.
    pub fn get_definition(&self) -> Result<Definition, DefinitionError> {
        let size = self.get_definition_size()?;
        if size as usize > MAX_COMPRESSED_SIZE {
            return Err(DefinitionError::Decompress);
        }
        let compressed = self.get_definition_raw(size)?;
        let json = decompress_definition(&compressed).ok_or(DefinitionError::Decompress)?;
        Definition::from_json(json)
    }

    /// The clockwise and counterclockwise keycodes.
    pub fn get_encoder(&self, layer: u8, index: u8) -> Result<[u16; 2], ProtocolError> {
        let response = self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_GET_ENCODER, layer, index])?;
        Ok([be16(&response, 0), be16(&response, 2)])
    }

    pub fn set_encoder(
        &self,
        layer: u8,
        index: u8,
        direction: u8,
        keycode: u16,
    ) -> Result<(), ProtocolError> {
        let [high, low] = keycode.to_be_bytes();
        self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_SET_ENCODER, layer, index, direction, high, low])?;
        Ok(())
    }

    pub fn get_unlock_status(&self) -> Result<UnlockStatus, ProtocolError> {
        let response = self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_GET_UNLOCK_STATUS])?;
        let keys = response[2..2 + UNLOCK_KEY_SLOTS * 2]
            .chunks_exact(2)
            .filter(|pair| pair[0] != UNUSED_SLOT && pair[1] != UNUSED_SLOT)
            .map(|pair| (pair[0], pair[1]))
            .collect();
        // Exactly 1 for in progress: a keyboard without this command sends it
        // back, whose second byte is the subcommand.
        Ok(UnlockStatus { unlocked: response[0] == 1, in_progress: response[1] == 1, keys })
    }

    pub fn unlock_start(&self) -> Result<(), ProtocolError> {
        self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_UNLOCK_START])?;
        Ok(())
    }

    /// The raw response: byte 0 is 1 once unlocked, byte 2 the remaining
    /// count. [`crate::UnlockTracker`] reads it.
    pub fn unlock_poll(&self) -> Result<Report, ProtocolError> {
        self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_UNLOCK_POLL])
    }

    pub fn lock(&self) -> Result<(), ProtocolError> {
        self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_LOCK])?;
        Ok(())
    }
}
