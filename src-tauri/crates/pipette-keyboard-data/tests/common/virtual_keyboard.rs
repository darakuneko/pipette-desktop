// SPDX-License-Identifier: GPL-2.0-or-later
//! The virtual keyboard, read with the load sequence a connect runs. No real
//! device is reached.

use std::sync::Mutex;

use pipette_keyboard_data::KeyboardData;
use pipette_layout::{KeyboardDefinition, parse_definition_layout};
use pipette_vial::{Definition, Geometry, HidError, MSG_LEN, Protocol, Report, Transport, load_keyboard};
use pipette_virtual_device::VirtualDevice;

pub struct Virtual(Mutex<VirtualDevice>);

impl Transport for Virtual {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        let mut report = [0; MSG_LEN];
        let len = data.len().min(MSG_LEN);
        report[..len].copy_from_slice(&data[..len]);
        self.0.lock().unwrap().handle_report(&report, 0).map_err(|_| HidError::NotOpen)
    }
}

fn geometry(definition: &Definition) -> Result<Geometry, String> {
    let parsed = KeyboardDefinition::from_value(definition.value.clone());
    let layout = parse_definition_layout(&parsed).map_err(|e| e.to_string())?;
    Ok(Geometry {
        rows: parsed.rows().unwrap_or_default() as u32,
        cols: parsed.cols().unwrap_or_default() as u32,
        encoder_count: layout.encoder_count,
    })
}

pub fn load() -> KeyboardData {
    let mut device = VirtualDevice::new();
    device.open();
    let protocol = Protocol::with_sleeper(Virtual(Mutex::new(device)), |_| {});
    let loaded = load_keyboard(&protocol, &geometry, &mut |_| {}).unwrap();
    KeyboardData::from(&loaded)
}
