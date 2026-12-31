// SPDX-License-Identifier: GPL-2.0-or-later
//! QMK settings.

use pipette_protocol::{
    CMD_VIA_VIAL_PREFIX, CMD_VIAL_QMK_SETTINGS_GET, CMD_VIAL_QMK_SETTINGS_QUERY, CMD_VIAL_QMK_SETTINGS_RESET,
    CMD_VIAL_QMK_SETTINGS_SET,
};

use super::Protocol;
use crate::error::ProtocolError;
use crate::transport::Transport;

impl<T: Transport> Protocol<T> {
    /// A page of supported QSIDs from `start_id`: little-endian u16 values,
    /// 0xFFFF ending the list.
    pub fn qmk_settings_query(&self, start_id: u16) -> Result<Vec<u8>, ProtocolError> {
        let [low, high] = start_id.to_le_bytes();
        let packet = [CMD_VIA_VIAL_PREFIX, CMD_VIAL_QMK_SETTINGS_QUERY, low, high];
        Ok(self.request_with_echo_retry(&packet)?.to_vec())
    }

    /// The 31 bytes after the status; the setting's width of them is the value
    /// (see [`crate::normalize_qmk_setting_data`]).
    pub fn qmk_settings_get(&self, qsid: u16) -> Result<Vec<u8>, ProtocolError> {
        let [low, high] = qsid.to_le_bytes();
        let response = self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_QMK_SETTINGS_GET, low, high])?;
        if response[0] != 0 {
            return Err(ProtocolError::QmkSettingGet(qsid));
        }
        Ok(response[1..].to_vec())
    }

    /// Data past the end of the report is dropped.
    pub fn qmk_settings_set(&self, qsid: u16, data: &[u8]) -> Result<(), ProtocolError> {
        let [low, high] = qsid.to_le_bytes();
        let mut packet = vec![CMD_VIA_VIAL_PREFIX, CMD_VIAL_QMK_SETTINGS_SET, low, high];
        packet.extend_from_slice(data);
        if self.request(&packet)?[0] != 0 {
            return Err(ProtocolError::QmkSettingSet(qsid));
        }
        Ok(())
    }

    /// Resets every QMK setting to its default.
    pub fn qmk_settings_reset(&self) -> Result<(), ProtocolError> {
        self.request(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_QMK_SETTINGS_RESET])?;
        Ok(())
    }
}
