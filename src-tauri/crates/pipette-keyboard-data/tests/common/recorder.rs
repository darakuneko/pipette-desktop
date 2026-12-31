// SPDX-License-Identifier: GPL-2.0-or-later
//! The reports a list of writes sends.

#![allow(dead_code)]

use std::sync::Mutex;

use pipette_keyboard_data::DeviceWrite;
use pipette_vial::{HidError, MSG_LEN, Protocol, ProtocolError, Report, Transport};

pub fn write<T: Transport>(protocol: &Protocol<T>, write: &DeviceWrite) -> Result<(), ProtocolError> {
    match write {
        DeviceWrite::Keycode { layer, row, col, keycode } => {
            protocol.set_keycode(*layer, *row, *col, *keycode)
        }
        DeviceWrite::Encoder { layer, index, direction, keycode } => {
            protocol.set_encoder(*layer, *index, *direction, *keycode)
        }
        DeviceWrite::MacroBuffer(data) => protocol.set_macro_buffer(data),
        DeviceWrite::LayoutOptions(options) => protocol.set_layout_options(*options),
        DeviceWrite::TapDance { index, entry } => protocol.set_tap_dance(*index, entry),
        DeviceWrite::Combo { index, entry } => protocol.set_combo(*index, entry),
        DeviceWrite::KeyOverride { index, entry } => protocol.set_key_override(*index, entry),
        DeviceWrite::AltRepeatKey { index, entry } => protocol.set_alt_repeat_key(*index, entry),
        DeviceWrite::QmkSetting { qsid, data } => protocol.qmk_settings_set(*qsid, data),
    }
}

#[derive(Default)]
struct Recorder(Mutex<Vec<String>>);

impl Transport for &Recorder {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        let mut report = [0_u8; MSG_LEN];
        report[..data.len()].copy_from_slice(data);
        // Without the trailing zeros, as the recording has them.
        let end = report.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
        self.0.lock().unwrap().push(report[..end].iter().map(|b| format!("{b:02x}")).collect());
        Ok([0; MSG_LEN])
    }
}

/// The reports the writes send, the macro buffer's left out: it is compared as
/// bytes.
pub fn packets(writes: &[DeviceWrite]) -> Vec<String> {
    let recorder = Recorder::default();
    let protocol = Protocol::with_sleeper(&recorder, |_| {});
    for w in writes.iter().filter(|w| !matches!(w, DeviceWrite::MacroBuffer(_))) {
        write(&protocol, w).unwrap();
    }
    recorder.0.into_inner().unwrap()
}
