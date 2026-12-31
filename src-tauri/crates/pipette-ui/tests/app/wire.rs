// SPDX-License-Identifier: GPL-2.0-or-later
//! The virtual keyboard in memory behind the real HID service, which a test
//! can pull out and plug in again.

use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pipette_hid::{HidBackend, HidError, HidHandle, HidService, RawDeviceInfo, Timing, VirtualDeviceMode};
use pipette_protocol::Report;
use pipette_virtual_device::VirtualDevice;

pub const ROWS: usize = 5;
pub const COLS: usize = 14;

const PATH: &[u8] = b"/dev/hidraw-test";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    u64::try_from(since.as_millis()).unwrap()
}

/// What the keyboard does other than a sound one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fault {
    #[default]
    None,
    /// It speaks a VIA protocol that is too old.
    OldProtocol,
    /// It cannot be opened.
    NoOpen,
}

pub struct Plug {
    device: Mutex<VirtualDevice>,
    listed: AtomicBool,
    fault: Mutex<Fault>,
    /// How long every answer takes.
    delay: Mutex<Duration>,
    /// How much longer the answer to a write takes.
    write_delay: Mutex<Duration>,
    /// Whether the definition is the one with layout options.
    options: AtomicBool,
    /// The keycode and keyboard value writes received.
    writes: Mutex<Vec<Report>>,
    /// A request starting with these bytes fails, once.
    fail_once: Mutex<Option<Vec<u8>>>,
    /// Unplugged when this many more keycode writes were taken.
    unplug_after: Mutex<Option<usize>>,
}

/// The virtual keyboard's definition with three layout options.
const WITH_OPTIONS: &[u8] = include_bytes!("options.lzma");

impl Plug {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            device: Mutex::new(VirtualDevice::new()),
            listed: AtomicBool::new(true),
            fault: Mutex::default(),
            delay: Mutex::default(),
            write_delay: Mutex::default(),
            options: AtomicBool::new(false),
            writes: Mutex::default(),
            fail_once: Mutex::default(),
            unplug_after: Mutex::default(),
        })
    }

    pub fn set_fault(&self, fault: Fault) {
        *lock(&self.fault) = fault;
    }

    pub fn set_write_delay(&self, delay: Duration) {
        *lock(&self.write_delay) = delay;
    }

    /// Gives the keyboard layout options, from its next connection.
    pub fn with_layout_options(&self) {
        self.options.store(true, Ordering::SeqCst);
    }

    /// The layout options the keyboard holds.
    pub fn layout_options(&self) -> u32 {
        lock(&self.device).state().layout_options
    }

    /// The writes of keycodes (0x05) and keyboard values (0x03) since the
    /// last call.
    pub fn taken(&self) -> Vec<Report> {
        std::mem::take(&mut *lock(&self.writes))
    }

    pub fn set_delay(&self, delay: Duration) {
        *lock(&self.delay) = delay;
    }

    /// Fails the next request that starts with `prefix`.
    pub fn fail_once(&self, prefix: &[u8]) {
        *lock(&self.fail_once) = Some(prefix.to_vec());
    }

    /// Pulls the keyboard out at the keycode write after `writes` more.
    pub fn unplug_after(&self, writes: usize) {
        *lock(&self.unplug_after) = Some(writes);
    }

    pub fn unplug(&self) {
        self.listed.store(false, Ordering::SeqCst);
    }

    pub fn plug_in(&self) {
        self.listed.store(true, Ordering::SeqCst);
    }

    /// The keycode the keyboard holds.
    pub fn key(&self, layer: usize, row: usize, col: usize) -> u16 {
        lock(&self.device).state().keymap[(layer * ROWS + row) * COLS + col]
    }

    /// Locks the keyboard again, as replugging it does.
    pub fn lock_keyboard(&self) {
        lock(&self.device).state_mut().unlocked = false;
    }

    pub fn unlocked(&self) -> bool {
        lock(&self.device).state().unlocked
    }

    pub fn press(&self, row: i32, col: i32) {
        lock(&self.device).state_mut().press_key(row, col);
    }

    pub fn release(&self, row: i32, col: i32) {
        lock(&self.device).state_mut().release_key(row, col);
    }

    /// Holds the unlock keys, with a short countdown.
    pub fn hold_unlock_keys(&self) {
        let mut device = lock(&self.device);
        let state = device.state_mut();
        state.unlock_counter_max = 3;
        state.unlock_counter = state.unlock_counter.min(3);
        state.press_key(0, 0);
        state.press_key(0, 1);
    }
}

struct Wire(Arc<Plug>);

struct Handle {
    plug: Arc<Plug>,
    answer: Mutex<Option<Report>>,
}

impl HidHandle for Handle {
    fn write(&self, data: &[u8]) -> Result<usize, HidError> {
        if !self.plug.listed.load(Ordering::SeqCst) {
            return Err(HidError::Backend("unplugged".into()));
        }
        // The report id precedes the message.
        let mut request = Report::default();
        request.copy_from_slice(&data[1..]);
        {
            let mut fail = lock(&self.plug.fail_once);
            if fail.as_ref().is_some_and(|prefix| request.starts_with(prefix)) {
                *fail = None;
                return Err(HidError::Backend("this write fails".into()));
            }
        }
        if request[0] == 0x05 {
            let mut left = lock(&self.plug.unplug_after);
            if let Some(n) = left.as_mut() {
                if *n == 0 {
                    *left = None;
                    self.plug.unplug();
                    return Err(HidError::Backend("unplugged".into()));
                }
                *n -= 1;
            }
        }
        if matches!(request[0], 0x03 | 0x05) {
            lock(&self.plug.writes).push(request);
            std::thread::sleep(*lock(&self.plug.write_delay));
        }
        std::thread::sleep(*lock(&self.plug.delay));
        let mut answer = lock(&self.plug.device).handle_report(&request, now_ms()).ok();
        if let Some(answer) = &mut answer {
            match *lock(&self.plug.fault) {
                // The VIA protocol version, big-endian after the command.
                Fault::OldProtocol if request[0] == 0x01 => answer[1..3].copy_from_slice(&[0, 8]),
                _ => {}
            }
            if self.plug.options.load(Ordering::SeqCst) && request[0] == 0xfe {
                serve_options(&request, answer);
            }
        }
        *lock(&self.answer) = answer;
        Ok(data.len())
    }

    fn read_timeout(&self, buf: &mut [u8], _: i32) -> Result<usize, HidError> {
        match lock(&self.answer).take() {
            Some(answer) => {
                buf[..answer.len()].copy_from_slice(&answer);
                Ok(answer.len())
            }
            None => Ok(0),
        }
    }
}

impl HidBackend for Wire {
    fn enumerate(&self) -> Result<Vec<RawDeviceInfo>, HidError> {
        if !self.0.listed.load(Ordering::SeqCst) {
            return Ok(Vec::new());
        }
        Ok(vec![RawDeviceInfo {
            path: CString::new(PATH).unwrap(),
            vendor_id: 0x7a79,
            product_id: 0xf063,
            serial_number: Some("vial:f64c2b3c".into()),
            product: Some("Virtual Keyboard".into()),
        }])
    }

    fn open_path(&self, path: &CString) -> Result<Arc<dyn HidHandle>, HidError> {
        let refused = *lock(&self.0.fault) == Fault::NoOpen;
        if refused || path.as_bytes() != PATH || !self.0.listed.load(Ordering::SeqCst) {
            return Err(HidError::NotOpen);
        }
        lock(&self.0.device).open();
        Ok(Arc::new(Handle { plug: Arc::clone(&self.0), answer: Mutex::new(None) }))
    }
}

/// Answers the definition's size (0xfe 0x01) and blocks (0xfe 0x02) with
/// [`WITH_OPTIONS`].
fn serve_options(request: &Report, answer: &mut Report) {
    if request[1] == 0x01 {
        *answer = Report::default();
        let size = u32::try_from(WITH_OPTIONS.len()).unwrap();
        answer[..4].copy_from_slice(&size.to_le_bytes());
    }
    if request[1] == 0x02 {
        let block = u32::from_le_bytes([request[2], request[3], request[4], request[5]]);
        *answer = Report::default();
        if let Some(rest) = WITH_OPTIONS.get(usize::try_from(block).unwrap() * 32..) {
            let length = rest.len().min(32);
            answer[..length].copy_from_slice(&rest[..length]);
        }
    }
}

/// A HID service that reaches only `plug`.
pub fn service(plug: &Arc<Plug>) -> Arc<HidService> {
    let timing = Timing::new(now_ms, std::thread::sleep);
    let wire = Box::new(Wire(Arc::clone(plug)));
    Arc::new(HidService::with_backend(wire, VirtualDeviceMode::Off, timing))
}
