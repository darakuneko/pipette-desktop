// SPDX-License-Identifier: GPL-2.0-or-later
// The commands against the virtual keyboard through HidService. The hardware
// backend given to the service is in memory, so no real device is reached.

#![allow(clippy::unwrap_used)]

use std::ffi::CString;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pipette_hid::{HidBackend, HidError, HidHandle, HidService, RawDeviceInfo, Timing, VirtualDeviceMode};
use pipette_vial::{
    AltRepeatKeyEntry, ComboEntry, Definition, Geometry, KeyOverrideEntry, LoadEvent, MSG_LEN, ProbeGeometry,
    ProbeHandle, Protocol, TapDanceEntry, UnlockStep, UnlockTracker, load_keyboard, run_probe_sequence,
};
use pipette_virtual_device::VirtualDevice;
use pipette_virtual_device::dataset::{
    DEFAULT_KEYMAP, VIRTUAL_DEVICE_PID, VIRTUAL_DEVICE_VID, build_default_macro_buffer,
};

use serde_json::Value;

const TICK_MS: u64 = 200;

/// Real hardware stand-in: nothing by default, or one keyboard that answers
/// like the virtual one.
#[derive(Default)]
struct Hardware {
    keyboard: Option<Arc<Mutex<VirtualDevice>>>,
}

struct Handle {
    keyboard: Arc<Mutex<VirtualDevice>>,
    response: Mutex<Option<[u8; MSG_LEN]>>,
}

impl HidBackend for Hardware {
    fn enumerate(&self) -> Result<Vec<RawDeviceInfo>, HidError> {
        Ok(self
            .keyboard
            .iter()
            .map(|_| RawDeviceInfo {
                path: c"test:hardware".to_owned(),
                vendor_id: 0x1234,
                product_id: 0x5678,
                serial_number: None,
                product: None,
            })
            .collect())
    }

    fn open_path(&self, _path: &CString) -> Result<Arc<dyn HidHandle>, HidError> {
        let keyboard = self.keyboard.clone().ok_or(HidError::NotOpen)?;
        keyboard.lock().unwrap().open();
        Ok(Arc::new(Handle { keyboard, response: Mutex::new(None) }))
    }
}

impl HidHandle for Handle {
    fn write(&self, data: &[u8]) -> Result<usize, HidError> {
        let response = self.keyboard.lock().unwrap().handle_report(&data[1..], 0)?;
        *self.response.lock().unwrap() = Some(response);
        Ok(data.len())
    }

    fn read_timeout(&self, buf: &mut [u8], _timeout_ms: i32) -> Result<usize, HidError> {
        let Some(response) = self.response.lock().unwrap().take() else {
            return Ok(0);
        };
        buf[..MSG_LEN].copy_from_slice(&response);
        Ok(MSG_LEN)
    }
}

/// A service in `Only` mode with the virtual keyboard open, and the clock the
/// keyboard sees.
fn open_virtual(hardware: Hardware) -> (HidService, Arc<AtomicU64>) {
    let clock = Arc::new(AtomicU64::new(1_000));
    let now = Arc::clone(&clock);
    let timing = Timing::new(move || now.load(Ordering::SeqCst), |_| {});
    let service = HidService::with_backend(Box::new(hardware), VirtualDeviceMode::Only, timing);
    assert!(service.open_device(VIRTUAL_DEVICE_VID, VIRTUAL_DEVICE_PID).unwrap());
    (service, clock)
}

fn protocol(service: &HidService) -> Protocol<&HidService> {
    Protocol::with_sleeper(service, |_: Duration| {})
}

fn json(definition: &Definition) -> Value {
    serde_json::from_str(&definition.json).expect("definition JSON")
}

/// The virtual keyboard's layout has no encoders.
fn matrix(definition: &Definition) -> Result<(u32, u32), String> {
    let side = |name: &str| {
        json(definition)["matrix"][name].as_u64().map(|n| n as u32).ok_or("no matrix".to_owned())
    };
    Ok((side("rows")?, side("cols")?))
}

fn geometry(definition: &Definition) -> Result<Geometry, String> {
    let (rows, cols) = matrix(definition)?;
    Ok(Geometry { rows, cols, encoder_count: 0 })
}

#[test]
fn loads_the_whole_keyboard() {
    let (service, _) = open_virtual(Hardware::default());
    let mut uids = Vec::new();
    let keyboard = load_keyboard(&protocol(&service), &geometry, &mut |event| {
        if let LoadEvent::Uid(uid) = event {
            uids.push(uid.to_owned());
        }
    })
    .unwrap();

    assert_eq!(uids, ["0x004b504754524956"]);
    assert_eq!((keyboard.via_protocol, keyboard.vial_protocol), (Some(9), Some(6)));
    assert_eq!(json(&keyboard.definition)["name"], "Virtual Keyboard");
    assert_eq!((keyboard.layers, keyboard.rows, keyboard.cols), (4, 5, 14));
    assert_eq!(keyboard.keymap, DEFAULT_KEYMAP);
    assert_eq!((keyboard.macro_count, keyboard.macro_buffer_size), (16, 900));
    assert_eq!(keyboard.macro_buffer, build_default_macro_buffer());
    assert_eq!(keyboard.tap_dance_entries.len(), 32);
    assert_eq!(keyboard.combo_entries.len(), 32);
    assert_eq!(keyboard.key_override_entries.len(), 32);
    assert_eq!(keyboard.alt_repeat_key_entries.len(), 32);
    assert_eq!(keyboard.dynamic_counts.feature_flags, 3);
    assert!(!keyboard.supported_qsids.is_empty());
    assert_eq!(keyboard.qmk_settings_values.len(), keyboard.supported_qsids.len());
    assert_eq!(keyboard.qmk_settings_values[&7], 200u16.to_le_bytes());
    assert_eq!(keyboard.lighting.vialrgb_version, Some(1));
    assert_eq!(keyboard.lighting.vialrgb_supported.len(), 26);
    let status = keyboard.unlock_status.unwrap();
    assert!(!status.unlocked);
    assert_eq!(status.keys, [(0, 0), (0, 1)]);
    assert_eq!(keyboard.connection_warning, None);
}

#[test]
fn sets_a_key_and_reads_it_back() {
    let (service, _) = open_virtual(Hardware::default());
    let p = protocol(&service);
    p.set_keycode(1, 2, 3, 0x1234).unwrap();
    let offset = (((14 * 5) + 2 * 14 + 3) * 2) as u16;
    assert_eq!(p.get_keymap_buffer(offset, 2).unwrap(), [0x12, 0x34]);
    let keyboard = load_keyboard(&p, &geometry, &mut |_| {}).unwrap();
    assert_eq!(keyboard.keycode(1, 2, 3), Some(0x1234));
}

/// Holds the unlock keys through a whole unlock sequence.
fn unlock(service: &HidService, clock: &AtomicU64) {
    let p = protocol(service);
    let device = service.virtual_device();
    device.set_unlock_counter_max(3);

    let keys = p.get_unlock_status().unwrap().keys;
    for (row, col) in keys {
        device.press_key(row.into(), col.into());
    }
    p.unlock_start().unwrap();
    assert!(p.get_unlock_status().unwrap().in_progress);

    let mut tracker = UnlockTracker::default();
    let mut step = UnlockStep::Waiting;
    for _ in 0..3 {
        assert_eq!(step, UnlockStep::Waiting);
        clock.fetch_add(TICK_MS, Ordering::SeqCst);
        step = tracker.record(p.unlock_poll());
    }
    assert_eq!(step, UnlockStep::Unlocked);
}

#[test]
fn changes_the_macro_buffer_of_an_unlocked_keyboard() {
    let (service, clock) = open_virtual(Hardware::default());
    let p = protocol(&service);
    let before = p.get_macro_buffer(900).unwrap();
    let mut macros = before.clone();
    for (i, byte) in macros.iter_mut().take(100).enumerate() {
        *byte = i as u8;
    }
    macros[899] = 0x7e;
    // A locked keyboard drops the write without an error.
    p.set_macro_buffer(&macros).unwrap();
    assert_eq!(p.get_macro_buffer(900).unwrap(), before);

    unlock(&service, &clock);
    p.set_macro_buffer(&macros).unwrap();
    assert_eq!(p.get_macro_buffer(900).unwrap(), macros);
}

#[test]
fn writes_each_dynamic_entry_kind() {
    let (service, _) = open_virtual(Hardware::default());
    let p = protocol(&service);

    let tap_dance =
        TapDanceEntry { on_tap: 4, on_hold: 0xe0, on_double_tap: 5, on_tap_hold: 6, tapping_term: 150 };
    p.set_tap_dance(3, &tap_dance).unwrap();
    assert_eq!(p.get_tap_dance(3).unwrap(), tap_dance);

    let combo = ComboEntry { key1: 4, key2: 5, key3: 6, key4: 7, output: 0x5221 };
    p.set_combo(31, &combo).unwrap();
    assert_eq!(p.get_combo(31).unwrap(), combo);

    let key_override = KeyOverrideEntry {
        trigger_key: 0x2a,
        replacement_key: 0x4c,
        layers: 0x0005,
        trigger_mods: 1,
        negative_mods: 2,
        suppressed_mods: 4,
        options: 0x15,
        enabled: true,
    };
    p.set_key_override(1, &key_override).unwrap();
    assert_eq!(p.get_key_override(1).unwrap(), key_override);

    let alt = AltRepeatKeyEntry { last_key: 4, alt_key: 5, allowed_mods: 0x0f, options: 3, enabled: true };
    p.set_alt_repeat_key(2, &alt).unwrap();
    assert_eq!(p.get_alt_repeat_key(2).unwrap(), alt);

    assert_eq!(p.get_tap_dance(32).unwrap_err().to_string(), "Failed to get tap dance entry 32");
}

#[test]
fn writes_and_resets_a_qmk_setting() {
    let (service, _) = open_virtual(Hardware::default());
    let p = protocol(&service);
    let tapping_term = || p.qmk_settings_get(7).unwrap()[..2].to_vec();
    p.qmk_settings_set(7, &300u16.to_le_bytes()).unwrap();
    assert_eq!(tapping_term(), 300u16.to_le_bytes());
    p.qmk_settings_reset().unwrap();
    assert_eq!(tapping_term(), 200u16.to_le_bytes());
    assert_eq!(p.qmk_settings_set(0xfffe, &[1]).unwrap_err().to_string(), "Failed to set QMK setting 65534");
}

#[test]
fn unlocks_with_the_held_keys_and_locks_again() {
    let (service, clock) = open_virtual(Hardware::default());
    let p = protocol(&service);
    unlock(&service, &clock);
    assert!(p.get_unlock_status().unwrap().unlocked);
    assert_eq!(p.get_matrix_state().unwrap()[..2], [0, 0b11]);

    p.lock().unwrap();
    assert!(!p.get_unlock_status().unwrap().unlocked);
}

#[test]
fn probes_another_keyboard_over_the_probe_handle() {
    let other = Arc::new(Mutex::new(VirtualDevice::new()));
    let (service, _) = open_virtual(Hardware { keyboard: Some(other) });
    let service = Arc::new(service);
    let probe = ProbeHandle::open(Arc::clone(&service), 0x1234, 0x5678, None).unwrap();
    let geometry = |definition: &Definition| {
        let (rows, cols) = matrix(definition)?;
        Ok(ProbeGeometry { rows, cols, encoder_indices: Vec::new() })
    };
    let result = run_probe_sequence(&probe, &geometry).unwrap();
    assert_eq!(result.name, "Virtual Keyboard");
    assert_eq!(result.keymap, DEFAULT_KEYMAP);
    assert_eq!((result.vial_protocol, result.layers, result.layout_options), (6, 4, 0));

    // Dropping the handle closes it.
    drop(probe);
    assert!(matches!(service.probe_send_receive(1, &[0x01]), Err(HidError::ProbeNotOpen)));
}
