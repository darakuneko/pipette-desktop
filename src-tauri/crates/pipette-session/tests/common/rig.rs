// SPDX-License-Identifier: GPL-2.0-or-later
// The virtual keyboard behind the device port, with faults: unplugging after
// a number of exchanges, failing chosen requests and posing as a second
// keyboard.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use pipette_hid::{
    DeviceInfo, DeviceType, HidBackend, HidError, HidHandle, HidService, Interface, RawDeviceInfo, Timing,
    VirtualDeviceController, VirtualDeviceMode,
};
use pipette_protocol::{Report, pad_report};
use pipette_session::{Clock, DevicePort, ManualClock};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

const OTHER_VID: u16 = 0x1111;
const OTHER_PID: u16 = 0x2222;

struct NoHardware;

impl HidBackend for NoHardware {
    fn enumerate(&self) -> Result<Vec<RawDeviceInfo>, HidError> {
        Ok(Vec::new())
    }

    fn open_path(&self, _path: &std::ffi::CString) -> Result<Arc<dyn HidHandle>, HidError> {
        Err(HidError::NotOpen)
    }
}

/// Fails requests starting with `prefix`: after `skip` of them, `times` in a
/// row.
struct Fault {
    prefix: Vec<u8>,
    skip: usize,
    times: usize,
}

#[derive(Default)]
struct State {
    /// Exchanges left before the keyboard is pulled out.
    budget: Option<usize>,
    faults: Vec<Fault>,
    log: Vec<Report>,
    other_open: bool,
    other_listed: bool,
    /// The VialRGB maximum brightness to report instead of the keyboard's.
    max_brightness: Option<u8>,
    /// Device lists left to fail.
    list_failures: usize,
}

type Hook = Box<dyn FnMut(&Report) + Send>;

pub struct Rig {
    hid: HidService,
    /// Another keyboard, which only a probe talks to.
    probed: HidService,
    state: Mutex<State>,
    unplugged: AtomicBool,
    /// Closing the keyboard panics while set.
    pub panic_on_close: AtomicBool,
    /// Called with each request before it is answered.
    hook: Mutex<Option<Hook>>,
}

impl Rig {
    pub fn new(clock: Arc<ManualClock>) -> Self {
        let service = || {
            let clock = Arc::clone(&clock);
            let timing = Timing::new(move || clock.now_ms(), |_| {});
            HidService::with_backend(Box::new(NoHardware), VirtualDeviceMode::Only, timing)
        };
        Self {
            hid: service(),
            probed: service(),
            state: Mutex::default(),
            unplugged: AtomicBool::new(false),
            panic_on_close: AtomicBool::new(false),
            hook: Mutex::new(None),
        }
    }

    pub fn probe_is_open(&self) -> bool {
        self.probed.virtual_device().get_state().open
    }

    pub fn controller(&self) -> VirtualDeviceController {
        self.hid.virtual_device()
    }

    pub fn virtual_keyboard(&self) -> Interface {
        self.hid.list_interfaces().unwrap().remove(0)
    }

    /// A second keyboard with its own uid and ids, sharing the contents.
    pub fn other_keyboard(&self) -> Interface {
        lock(&self.state).other_listed = true;
        let info = DeviceInfo {
            vendor_id: OTHER_VID,
            product_id: OTHER_PID,
            product_name: "Other".into(),
            serial_number: "other".into(),
            device_type: DeviceType::Vial,
        };
        Interface { info, path: c"other".into() }
    }

    pub fn report_max_brightness(&self, max: u8) {
        lock(&self.state).max_brightness = Some(max);
    }

    pub fn fail_lists(&self, times: usize) {
        lock(&self.state).list_failures = times;
    }

    pub fn unplug(&self) {
        self.unplugged.store(true, Ordering::SeqCst);
    }

    pub fn plug(&self) {
        self.unplugged.store(false, Ordering::SeqCst);
        lock(&self.state).budget = None;
    }

    pub fn is_unplugged(&self) -> bool {
        self.unplugged.load(Ordering::SeqCst)
    }

    /// Pulls the keyboard out after `exchanges` more requests.
    pub fn unplug_after(&self, exchanges: usize) {
        lock(&self.state).budget = Some(exchanges);
    }

    /// Fails the requests starting with `prefix`: after `skip` of them,
    /// `times` in a row.
    pub fn fail(&self, prefix: &[u8], skip: usize, times: usize) {
        lock(&self.state).faults.push(Fault { prefix: prefix.to_vec(), skip, times });
    }

    pub fn on_request(&self, hook: impl FnMut(&Report) + Send + 'static) {
        *lock(&self.hook) = Some(Box::new(hook));
    }

    pub fn clear_log(&self) {
        lock(&self.state).log.clear();
    }

    pub fn log(&self) -> Vec<Report> {
        lock(&self.state).log.clone()
    }

    /// The requests sent that start with `prefix`.
    pub fn sent(&self, prefix: &[u8]) -> Vec<Report> {
        self.log().into_iter().filter(|r| r.starts_with(prefix)).collect()
    }

    /// The keycode the keyboard itself holds.
    pub fn device_key(&self, layer: u8, row: u8, col: u8) -> u16 {
        let offset = ((u16::from(layer) * 5 + u16::from(row)) * 14 + u16::from(col)) * 2;
        let [high, low] = offset.to_be_bytes();
        let report = self.hid.send_receive(&[0x12, high, low, 2]).unwrap();
        u16::from_be_bytes([report[4], report[5]])
    }
}

fn is_other(device: &Interface) -> bool {
    (device.info.vendor_id, device.info.product_id) == (OTHER_VID, OTHER_PID)
}

impl DevicePort for Rig {
    fn list_devices(&self) -> Result<Vec<Interface>, HidError> {
        if self.is_unplugged() {
            return Ok(Vec::new());
        }
        {
            let mut state = lock(&self.state);
            if state.list_failures > 0 {
                state.list_failures -= 1;
                return Err(HidError::Backend("injected".into()));
            }
        }
        let mut devices = self.hid.list_interfaces()?;
        if lock(&self.state).other_listed {
            devices.push(self.other_keyboard());
        }
        Ok(devices)
    }

    fn send(&self, data: &[u8]) -> Result<(), HidError> {
        self.hid.send(data)
    }

    fn caught_up(&self) -> bool {
        self.hid.caught_up()
    }

    fn open_device(&self, device: &Interface) -> Result<bool, HidError> {
        if self.is_unplugged() {
            return Ok(false);
        }
        let other = is_other(device);
        lock(&self.state).other_open = other;
        if other {
            return self.hid.open_interface(&self.virtual_keyboard());
        }
        self.hid.open_interface(device)
    }

    fn close_device(&self) {
        self.hid.close_device();
        assert!(!self.panic_on_close.load(Ordering::SeqCst), "a bug under the close");
    }

    fn is_device_open(&self) -> Result<bool, HidError> {
        Ok(!self.is_unplugged() && self.hid.is_device_open()?)
    }

    fn send_receive(&self, data: &[u8], _again: &mut dyn FnMut(u32) -> bool) -> Result<Report, HidError> {
        let request = pad_report(data);
        if let Some(hook) = lock(&self.hook).as_mut() {
            hook(&request);
        }
        let (other, max_brightness) = {
            let mut state = lock(&self.state);
            if let Some(budget) = &mut state.budget {
                if *budget == 0 {
                    self.unplugged.store(true, Ordering::SeqCst);
                } else {
                    *budget -= 1;
                }
            }
            if self.is_unplugged() {
                return Err(HidError::Backend("unplugged".into()));
            }
            for fault in &mut state.faults {
                if !request.starts_with(&fault.prefix) || fault.times == 0 {
                    continue;
                }
                if fault.skip > 0 {
                    fault.skip -= 1;
                    continue;
                }
                fault.times -= 1;
                return Err(HidError::Backend("injected".into()));
            }
            state.log.push(request);
            (state.other_open, state.max_brightness)
        };
        let mut response = self.hid.send_receive(data)?;
        // CMD_VIAL_GET_KEYBOARD_ID: the uid follows the protocol version.
        if other && request[0] == 0xfe && request[1] == 0x00 {
            response[4..12].copy_from_slice(&0x1111_1111_1111_1111_u64.to_le_bytes());
        }
        // CMD_VIA_LIGHTING_GET_VALUE, VIALRGB_GET_INFO
        if let Some(max) = max_brightness
            && request.starts_with(&[0x08, 0x40])
        {
            response[4] = max;
        }
        Ok(response)
    }

    /// Finds the second keyboard, and nothing else.
    fn probe_open(&self, device: &Interface) -> Result<u32, HidError> {
        if !is_other(device) {
            return Err(HidError::ProbeTargetNotFound);
        }
        self.probed.open_interface(&self.virtual_keyboard())?;
        Ok(1)
    }

    fn probe_send_receive(&self, _id: u32, data: &[u8]) -> Result<Report, HidError> {
        self.probed.send_receive(data)
    }

    fn probe_close(&self, _id: u32) {
        self.probed.close_device();
    }

    fn place(&self, _: &Interface) -> Option<String> {
        None
    }
}
