// SPDX-License-Identifier: GPL-2.0-or-later

use pipette_hid::HidError;

use crate::constants::ECHO_DETECTED_MSG;

#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error(transparent)]
    Transport(#[from] HidError),
    /// The device sent the request back on every attempt: it does not
    /// implement the command.
    #[error("{ECHO_DETECTED_MSG}")]
    EchoDetected,
    #[error("Failed to get {kind} entry {index}")]
    DynamicEntry { kind: &'static str, index: u8 },
    #[error("Failed to get QMK setting {0}")]
    QmkSettingGet(u16),
    #[error("Failed to set QMK setting {0}")]
    QmkSettingSet(u16),
    /// Nothing was sent.
    #[error("Macro data of {0} bytes does not fit a 16-bit offset")]
    MacroBufferTooLarge(usize),
}
