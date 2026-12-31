// SPDX-License-Identifier: GPL-2.0-or-later
//! The virtual keyboard in memory behind the real HID service, which a test
//! can pull out and plug in again.

use std::collections::{BTreeMap, HashSet};
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pipette_hid::{HidBackend, HidError, HidHandle, HidService, RawDeviceInfo, Timing, VirtualDeviceMode};
use pipette_protocol::Report;
use pipette_virtual_device::VirtualDevice;
use pipette_virtual_device::qmk_settings::qmk_settings_get;

pub const ROWS: usize = 5;
pub const COLS: usize = 14;

const PATH: &[u8] = b"/dev/hidraw-test";
/// A second keyboard, which answers as the first does.
const TWIN_PATH: &[u8] = b"/dev/hidraw-twin";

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
    /// Whether a second keyboard is listed beside it.
    twin: AtomicBool,
    fault: Mutex<Fault>,
    /// How long every answer takes.
    delay: Mutex<Duration>,
    /// How much longer the answer to a write takes.
    write_delay: Mutex<Duration>,
    /// Writes wait while this is set.
    holding: AtomicBool,
    /// Whether the definition is the one with layout options.
    options: AtomicBool,
    /// The keycode and keyboard value writes received.
    writes: Mutex<Vec<Report>>,
    /// The QMK setting commands, as (sub command, QSID), the keyboard answers
    /// with an error.
    refused_settings: Mutex<HashSet<(u8, u16)>>,
    /// The QMK backlight and underglow of a keyboard that has them, by value
    /// id; `None` for the VialRGB keyboard.
    qmk_lighting: Mutex<Option<BTreeMap<u8, [u8; 2]>>>,
    /// A request starting with these bytes fails, once.
    fail_once: Mutex<Option<Vec<u8>>>,
    /// Unplugged when this many more keycode writes were taken.
    unplug_after: Mutex<Option<usize>>,
    /// The keycodes of an encoder on every layer, for a keyboard with one:
    /// clockwise and counterclockwise by layer.
    encoder: Mutex<Option<BTreeMap<u8, [u16; 2]>>>,
}

/// The virtual keyboard's definition with a backlight and underglow.
const WITH_QMK_LIGHTING: &[u8] = include_bytes!("qmk-lighting.lzma");

/// The virtual keyboard's definition with one encoder.
const WITH_ENCODER: &[u8] = include_bytes!("encoder.lzma");

/// The sub commands of the QMK settings.
pub const QMK_GET: u8 = 0x0a;
pub const QMK_SET: u8 = 0x0b;

/// The virtual keyboard's definition with three layout options.
const WITH_OPTIONS: &[u8] = include_bytes!("options.lzma");

impl Plug {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            device: Mutex::new(VirtualDevice::new()),
            listed: AtomicBool::new(true),
            twin: AtomicBool::new(false),
            fault: Mutex::default(),
            delay: Mutex::default(),
            write_delay: Mutex::default(),
            holding: AtomicBool::new(false),
            options: AtomicBool::new(false),
            writes: Mutex::default(),
            refused_settings: Mutex::default(),
            qmk_lighting: Mutex::default(),
            fail_once: Mutex::default(),
            unplug_after: Mutex::default(),
            encoder: Mutex::default(),
        })
    }

    pub fn set_fault(&self, fault: Fault) {
        *lock(&self.fault) = fault;
    }

    pub fn set_write_delay(&self, delay: Duration) {
        *lock(&self.write_delay) = delay;
    }

    /// Makes it a keyboard with a QMK backlight and underglow, from its next
    /// connection. The virtual keyboard has neither, so this wire answers for
    /// them as vial-gui asks for them: get and set by value id, two bytes for
    /// the colour, and save.
    pub fn with_qmk_lighting(&self) {
        *lock(&self.qmk_lighting) = Some(BTreeMap::new());
    }

    /// The bytes of the QMK lighting value `id`.
    pub fn lighting(&self, id: u8) -> [u8; 2] {
        lock(&self.qmk_lighting).as_ref().and_then(|v| v.get(&id).copied()).unwrap_or_default()
    }

    /// The mode, speed, hue, saturation and value of VialRGB.
    pub fn vialrgb(&self) -> (u16, u8, u8, u8, u8) {
        let device = lock(&self.device);
        let rgb = &device.state().rgb;
        (rgb.mode, rgb.speed, rgb.hue, rgb.sat, rgb.val)
    }

    /// Answers the QMK setting command `command` of `qsid` with an error.
    pub fn refuse_setting(&self, command: u8, qsid: u16) {
        lock(&self.refused_settings).insert((command, qsid));
    }

    pub fn accept_settings(&self) {
        lock(&self.refused_settings).clear();
    }

    /// The bytes the keyboard holds for the QMK setting `qsid`.
    pub fn setting(&self, qsid: u16, width: usize) -> Vec<u8> {
        let device = lock(&self.device);
        let mut buffer = [0; 32];
        qmk_settings_get(&device.state().qmk_settings, qsid, &mut buffer, 0);
        buffer[..width].to_vec()
    }

    /// Keeps a write unanswered until it is let go, as a slow keyboard does.
    pub fn hold_writes(&self, hold: bool) {
        self.holding.store(hold, Ordering::SeqCst);
    }

    /// Gives the keyboard an encoder holding `codes` on every layer, from its
    /// next connection. The virtual keyboard has none, so this wire answers
    /// for it.
    pub fn with_encoder(&self, codes: [u16; 2]) {
        *lock(&self.encoder) = Some((0..16).map(|layer| (layer, codes)).collect());
    }

    /// The keycodes of the encoder on `layer`.
    pub fn encoder(&self, layer: u8) -> [u16; 2] {
        lock(&self.encoder).as_ref().and_then(|e| e.get(&layer).copied()).unwrap_or_default()
    }

    /// Gives the keyboard layout options, from its next connection.
    pub fn with_layout_options(&self) {
        self.options.store(true, Ordering::SeqCst);
    }

    /// The layout options the keyboard holds.
    pub fn layout_options(&self) -> u32 {
        lock(&self.device).state().layout_options
    }

    /// The writes of keycodes (0x05), keyboard values (0x03), lighting (0x07,
    /// 0x09) and QMK settings since the last call.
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

    /// Plugs a second keyboard in or pulls it out.
    pub fn set_twin(&self, plugged: bool) {
        self.twin.store(plugged, Ordering::SeqCst);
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
        let qsid = u16::from_le_bytes([request[2], request[3]]);
        let setting = (request[0] == 0xfe).then(|| (request[1], qsid));
        if let Some(refused) = setting
            && lock(&self.plug.refused_settings).contains(&refused)
        {
            let mut answer = request;
            answer[0] = 1;
            *lock(&self.answer) = Some(answer);
            return Ok(data.len());
        }
        if matches!(request[0], 0x03 | 0x05 | 0x07 | 0x09)
            || setting.is_some_and(|(command, _)| command == QMK_SET)
        {
            lock(&self.plug.writes).push(request);
            std::thread::sleep(*lock(&self.plug.write_delay));
            while self.plug.holding.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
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
                serve_definition(WITH_OPTIONS, &request, answer);
            }
        }
        if let Some(encoder) = lock(&self.plug.encoder).as_mut() {
            serve_encoder(encoder, &request, &mut answer);
        }
        if let Some(values) = lock(&self.plug.qmk_lighting).as_mut() {
            serve_lighting(values, &request, &mut answer);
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
        let device = |path: &[u8], product: &str| RawDeviceInfo {
            path: CString::new(path).unwrap(),
            vendor_id: 0x7a79,
            product_id: 0xf063,
            serial_number: Some("vial:f64c2b3c".into()),
            product: Some(product.into()),
        };
        let mut listed = vec![device(PATH, "Virtual Keyboard")];
        if self.0.twin.load(Ordering::SeqCst) {
            listed.push(device(TWIN_PATH, "Second Keyboard"));
        }
        Ok(listed)
    }

    fn open_path(&self, path: &CString) -> Result<Arc<dyn HidHandle>, HidError> {
        let refused = *lock(&self.0.fault) == Fault::NoOpen;
        let listed =
            path.as_bytes() == PATH || path.as_bytes() == TWIN_PATH && self.0.twin.load(Ordering::SeqCst);
        if refused || !listed || !self.0.listed.load(Ordering::SeqCst) {
            return Err(HidError::NotOpen);
        }
        lock(&self.0.device).open();
        Ok(Arc::new(Handle { plug: Arc::clone(&self.0), answer: Mutex::new(None) }))
    }
}

/// Answers the definition with an encoder, and reads (0xfe 0x03) and writes
/// (0xfe 0x04) it.
fn serve_encoder(encoder: &mut BTreeMap<u8, [u16; 2]>, request: &Report, answer: &mut Option<Report>) {
    if request[0] != 0xfe {
        return;
    }
    let mut reply = answer.unwrap_or_default();
    serve_definition(WITH_ENCODER, request, &mut reply);
    let codes = encoder.entry(request[2]).or_default();
    match request[1] {
        0x03 => {
            reply = Report::default();
            reply[..2].copy_from_slice(&codes[0].to_be_bytes());
            reply[2..4].copy_from_slice(&codes[1].to_be_bytes());
        }
        0x04 => codes[usize::from(request[4] & 1)] = u16::from_be_bytes([request[5], request[6]]),
        _ => {}
    }
    *answer = Some(reply);
}

/// Answers the definition's size (0xfe 0x01) and blocks (0xfe 0x02) with
/// `definition`.
fn serve_definition(definition: &[u8], request: &Report, answer: &mut Report) {
    if request[1] == 0x01 {
        *answer = Report::default();
        let size = u32::try_from(definition.len()).unwrap();
        answer[..4].copy_from_slice(&size.to_le_bytes());
    }
    if request[1] == 0x02 {
        let block = u32::from_le_bytes([request[2], request[3], request[4], request[5]]);
        *answer = Report::default();
        if let Some(rest) = definition.get(usize::try_from(block).unwrap() * 32..) {
            let length = rest.len().min(32);
            answer[..length].copy_from_slice(&rest[..length]);
        }
    }
}

/// Answers a QMK lighting get or set, and the definition that names them.
fn serve_lighting(values: &mut BTreeMap<u8, [u8; 2]>, request: &Report, answer: &mut Option<Report>) {
    let Some(answer) = answer else { return };
    match request[0] {
        0x07 => {
            values.insert(request[1], [request[2], request[3]]);
            *answer = *request;
        }
        0x08 => {
            *answer = *request;
            answer[2..4].copy_from_slice(&values.get(&request[1]).copied().unwrap_or_default());
        }
        0xfe => serve_definition(WITH_QMK_LIGHTING, request, answer),
        _ => {}
    }
}

/// A HID service that reaches only `plug`.
pub fn service(plug: &Arc<Plug>) -> Arc<HidService> {
    let timing = Timing::new(now_ms, std::thread::sleep);
    let wire = Box::new(Wire(Arc::clone(plug)));
    Arc::new(HidService::with_backend(wire, VirtualDeviceMode::Off, timing))
}
