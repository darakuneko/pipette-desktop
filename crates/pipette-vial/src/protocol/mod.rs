// SPDX-License-Identifier: GPL-2.0-or-later
//! The commands, one method each. VIA commands are `[cmd, ...args]`; Vial
//! commands are `[0xFE, subcmd, ...args]`; both zero-padded to 32 bytes.

mod dynamic;
mod lighting;
mod qmk;
mod vial;

use std::time::Duration;

use pipette_protocol::{
    BUFFER_FETCH_CHUNK, CMD_VIA_GET_KEYBOARD_VALUE, CMD_VIA_GET_LAYER_COUNT, CMD_VIA_GET_PROTOCOL_VERSION,
    CMD_VIA_KEYMAP_GET_BUFFER, CMD_VIA_MACRO_GET_BUFFER, CMD_VIA_MACRO_GET_BUFFER_SIZE,
    CMD_VIA_MACRO_GET_COUNT, CMD_VIA_MACRO_SET_BUFFER, CMD_VIA_SET_KEYBOARD_VALUE, CMD_VIA_SET_KEYCODE,
    Report, VIA_LAYOUT_OPTIONS, VIA_SWITCH_MATRIX_STATE, pad_report,
};

use crate::constants::{ECHO_RETRY_COUNT, ECHO_RETRY_DELAY_MS};
use crate::error::ProtocolError;
use crate::transport::{Sleeper, ThreadSleeper, Transport};

/// An echo is judged on this many leading bytes: two would match a valid
/// answer such as QSID 0x09FE.
const ECHO_CHECK_BYTES: usize = 4;

/// Bytes the 16-bit offset of a buffer request can address.
pub(crate) const MAX_BUFFER_BYTES: usize = 1 << 16;

fn be16(report: &Report, offset: usize) -> u16 {
    u16::from_be_bytes([report[offset], report[offset + 1]])
}

fn le16(report: &Report, offset: usize) -> u16 {
    u16::from_le_bytes([report[offset], report[offset + 1]])
}

/// The commands of one keyboard.
pub struct Protocol<T> {
    transport: T,
    sleeper: Box<dyn Sleeper>,
}

impl<T: Transport> Protocol<T> {
    pub fn new(transport: T) -> Self {
        Self::with_sleeper(transport, ThreadSleeper)
    }

    /// `sleeper` waits between the attempts of a command that was echoed.
    pub fn with_sleeper(transport: T, sleeper: impl Sleeper + 'static) -> Self {
        Self { transport, sleeper: Box::new(sleeper) }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Sends `bytes` zero-padded to a report and returns the response.
    fn request(&self, bytes: &[u8]) -> Result<Report, ProtocolError> {
        Ok(self.transport.send_receive(&pad_report(bytes))?)
    }

    /// Like [`Self::request`], sending again while the device echoes the
    /// request, up to ECHO_RETRY_COUNT attempts.
    fn request_with_echo_retry(&self, bytes: &[u8]) -> Result<Report, ProtocolError> {
        let packet = pad_report(bytes);
        for attempt in 0..ECHO_RETRY_COUNT {
            let response = self.transport.send_receive(&packet)?;
            if response[..ECHO_CHECK_BYTES] != packet[..ECHO_CHECK_BYTES] {
                return Ok(response);
            }
            if attempt + 1 < ECHO_RETRY_COUNT {
                self.sleeper.sleep(Duration::from_millis(ECHO_RETRY_DELAY_MS));
            }
        }
        Err(ProtocolError::EchoDetected)
    }

    pub fn get_protocol_version(&self) -> Result<u16, ProtocolError> {
        Ok(be16(&self.request(&[CMD_VIA_GET_PROTOCOL_VERSION])?, 1))
    }

    pub fn get_layer_count(&self) -> Result<u8, ProtocolError> {
        Ok(self.request(&[CMD_VIA_GET_LAYER_COUNT])?[1])
    }

    /// Up to `size` bytes (at most 28 come back) of the keymap buffer, two
    /// big-endian bytes per keycode, from the byte `offset`.
    pub fn get_keymap_buffer(&self, offset: u16, size: u8) -> Result<Vec<u8>, ProtocolError> {
        let [high, low] = offset.to_be_bytes();
        let response = self.request(&[CMD_VIA_KEYMAP_GET_BUFFER, high, low, size])?;
        let end = response.len().min(4 + usize::from(size));
        Ok(response[4..end].to_vec())
    }

    pub fn set_keycode(&self, layer: u8, row: u8, col: u8, keycode: u16) -> Result<(), ProtocolError> {
        let [high, low] = keycode.to_be_bytes();
        self.request(&[CMD_VIA_SET_KEYCODE, layer, row, col, high, low])?;
        Ok(())
    }

    pub fn get_layout_options(&self) -> Result<u32, ProtocolError> {
        let response = self.request(&[CMD_VIA_GET_KEYBOARD_VALUE, VIA_LAYOUT_OPTIONS])?;
        Ok(u32::from_be_bytes([response[2], response[3], response[4], response[5]]))
    }

    pub fn set_layout_options(&self, options: u32) -> Result<(), ProtocolError> {
        let [a, b, c, d] = options.to_be_bytes();
        self.request(&[CMD_VIA_SET_KEYBOARD_VALUE, VIA_LAYOUT_OPTIONS, a, b, c, d])?;
        Ok(())
    }

    pub fn get_macro_count(&self) -> Result<u8, ProtocolError> {
        Ok(self.request(&[CMD_VIA_MACRO_GET_COUNT])?[1])
    }

    pub fn get_macro_buffer_size(&self) -> Result<u16, ProtocolError> {
        Ok(be16(&self.request(&[CMD_VIA_MACRO_GET_BUFFER_SIZE])?, 1))
    }

    /// The first `total_size` bytes of the macro buffer, 28 per request.
    pub fn get_macro_buffer(&self, total_size: u16) -> Result<Vec<u8>, ProtocolError> {
        let total = usize::from(total_size);
        let mut buffer = Vec::with_capacity(total);
        for offset in (0..total).step_by(BUFFER_FETCH_CHUNK) {
            let size = BUFFER_FETCH_CHUNK.min(total - offset);
            let [high, low] = (offset as u16).to_be_bytes();
            let response = self.request(&[CMD_VIA_MACRO_GET_BUFFER, high, low, size as u8])?;
            buffer.extend_from_slice(&response[4..4 + size]);
        }
        Ok(buffer)
    }

    /// Writes `data` from the start of the macro buffer, 28 bytes per request.
    /// Data past the 16-bit offset is refused before anything is sent: its
    /// offsets would wrap and overwrite the start. The TypeScript writes on.
    pub fn set_macro_buffer(&self, data: &[u8]) -> Result<(), ProtocolError> {
        if data.len() > MAX_BUFFER_BYTES {
            return Err(ProtocolError::MacroBufferTooLarge(data.len()));
        }
        for (index, chunk) in data.chunks(BUFFER_FETCH_CHUNK).enumerate() {
            let [high, low] = ((index * BUFFER_FETCH_CHUNK) as u16).to_be_bytes();
            let mut packet = vec![CMD_VIA_MACRO_SET_BUFFER, high, low, chunk.len() as u8];
            packet.extend_from_slice(chunk);
            self.request(&packet)?;
        }
        Ok(())
    }

    /// The response of the switch matrix state request from byte 2.
    pub fn get_matrix_state(&self) -> Result<Vec<u8>, ProtocolError> {
        Ok(self.request(&[CMD_VIA_GET_KEYBOARD_VALUE, VIA_SWITCH_MATRIX_STATE])?[2..].to_vec())
    }
}
