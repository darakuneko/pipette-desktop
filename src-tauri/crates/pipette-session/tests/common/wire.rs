// SPDX-License-Identifier: GPL-2.0-or-later
// Virtual keyboards behind the real HidService, so that its retries and its
// choice of interface are the ones in play: several keyboards of one model,
// a silent one, a busy one that answers late, a dead handle and a log of what
// each was sent.

use std::collections::VecDeque;
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use pipette_hid::{HidBackend, HidError, HidHandle, HidService, RawDeviceInfo, Timing, VirtualDeviceMode};
use pipette_protocol::Report;
use pipette_session::*;
use pipette_virtual_device::VirtualDevice;

use super::{FakeApp, FakeCloud, FakeFiles, FakeRecorder, START_MS};

/// Reports the endpoint of vial-qmk holds while the keyboard does not read
/// them (RAW_OUT_CAPACITY); then a write times out.
const CAPACITY: usize = 4;
/// How long hidraw waits for a write to be taken.
const WRITE_WAIT_MS: u64 = 5_000;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub type Hook = Box<dyn FnMut() + Send>;

/// One keyboard. All are of one model with one serial number, as keyboards
/// are: only the path differs.
pub struct Plug {
    path: CString,
    /// Where it is plugged in; `None` when the system does not tell.
    place: Mutex<Option<String>>,
    pub device: Mutex<VirtualDevice>,
    pub listed: AtomicBool,
    /// Takes requests and never answers.
    pub silent: AtomicBool,
    /// Keeps up to CAPACITY requests and answers them all, in order, once it
    /// is free again, as while it runs a macro.
    pub busy: AtomicBool,
    pub kept: Mutex<Vec<Report>>,
    /// V-USB: reports arrive in packets of 8 bytes, one of which is taken while busy.
    pub vusb: AtomicBool,
    pub packets: Mutex<Vec<u8>>,
    pub on_request: Mutex<Option<(Vec<u8>, Hook)>>,
    /// Becomes busy as a request starting with this arrives.
    pub busy_on: Mutex<Vec<u8>>,
    /// Gives the version with nothing behind it.
    pub no_echo: AtomicBool,
    /// How long each request takes, ms.
    pub latency: AtomicU64,
    /// Requests it starts with these bytes get no answer.
    ignored: Mutex<Vec<u8>>,
    /// The next answer to a request starting with these bytes comes wrong.
    garbled: Mutex<Option<Vec<u8>>>,
    /// The open handle fails, though the path stays listed.
    pub dead: AtomicBool,
    /// The path cannot be opened.
    pub refuses: AtomicBool,
    /// Another keyboard is at the path: it gives another uid.
    pub replaced: AtomicBool,
    log: Mutex<Vec<Report>>,
    /// Called on every read that times out.
    on_timeout: Mutex<Option<Hook>>,
}

impl Plug {
    /// The requests starting with `prefix` get no answer from now on; none
    /// with an empty prefix.
    pub fn ignore(&self, prefix: &[u8]) {
        *lock(&self.ignored) = prefix.to_vec();
    }

    /// The next answer to a request starting with `prefix` has other bytes in
    /// place of the value it should carry.
    pub fn garble_once(&self, prefix: &[u8]) {
        *lock(&self.garbled) = Some(prefix.to_vec());
    }

    pub fn set_place(&self, place: &str) {
        *lock(&self.place) = Some(place.to_owned());
    }

    pub fn log(&self) -> Vec<Report> {
        lock(&self.log).clone()
    }

    pub fn clear_log(&self) {
        lock(&self.log).clear();
    }

    pub fn sent(&self, prefix: &[u8]) -> Vec<Report> {
        self.log().into_iter().filter(|r| r.starts_with(prefix)).collect()
    }

    pub fn on_timeout(&self, hook: impl FnMut() + Send + 'static) {
        *lock(&self.on_timeout) = Some(Box::new(hook));
    }

    pub fn key(&self, layer: usize, row: usize, col: usize) -> u16 {
        lock(&self.device).state().keymap[(layer * 5 + row) * 14 + col]
    }

    pub fn hold_unlock_keys(&self, held: bool) {
        let mut device = lock(&self.device);
        let state = device.state_mut();
        state.unlock_counter_max = 3;
        state.unlock_counter = state.unlock_counter.min(3);
        state.matrix[0][0] = held;
        state.matrix[0][1] = held;
    }

    pub fn press(&self, row: usize, col: usize, down: bool) {
        lock(&self.device).state_mut().matrix[row][col] = down;
    }

    pub fn state(&self) -> (bool, bool) {
        let device = lock(&self.device);
        (device.state().unlocked, device.state().unlock_in_progress)
    }

    pub fn set_state(&self, unlocked: bool, in_progress: bool) {
        let mut device = lock(&self.device);
        device.state_mut().unlocked = unlocked;
        device.state_mut().unlock_in_progress = in_progress;
    }
}

#[derive(Clone)]
struct Wire {
    clock: Arc<ManualClock>,
    plugs: Vec<Arc<Plug>>,
}

struct Handle {
    clock: Arc<ManualClock>,
    plug: Arc<Plug>,
    /// The answers that have arrived on this handle.
    answers: Mutex<VecDeque<Report>>,
}

impl Handle {
    fn answer(&self, request: Report) -> Option<Report> {
        let ignored = lock(&self.plug.ignored);
        if !ignored.is_empty() && request.starts_with(&ignored) {
            return None;
        }
        let mut answer = lock(&self.plug.device).handle_report(&request, self.clock.now_ms()).ok()?;
        // CMD_VIAL_GET_KEYBOARD_ID: the uid follows the protocol version.
        if self.plug.replaced.load(Ordering::SeqCst) && request.starts_with(&[0xfe, 0x00]) {
            answer[4..12].copy_from_slice(&0x1111_1111_1111_1111_u64.to_le_bytes());
        }
        if lock(&self.plug.garbled).take_if(|prefix| request.starts_with(prefix)).is_some() {
            answer[1..12].iter_mut().for_each(|byte| *byte ^= 0x5a);
        }
        if request[0] == 1 && self.plug.no_echo.load(Ordering::SeqCst) {
            answer[3..].fill(0);
        }
        Some(answer)
    }

    /// Once free, the keyboard answers what it kept, in order.
    fn catch_up(&self) {
        if self.plug.busy.load(Ordering::SeqCst) {
            return;
        }
        for request in std::mem::take(&mut *lock(&self.plug.kept)) {
            let answer = self.answer(request);
            lock(&self.answers).extend(answer);
        }
    }
}

impl HidHandle for Handle {
    fn write(&self, data: &[u8]) -> Result<usize, HidError> {
        if self.plug.dead.load(Ordering::SeqCst) {
            return Err(HidError::Backend("dead handle".into()));
        }
        // The report id precedes the message.
        let mut request = Report::default();
        request.copy_from_slice(&data[1..]);
        {
            let on = lock(&self.plug.busy_on);
            if !on.is_empty() && request.starts_with(&on) {
                self.plug.busy.store(true, Ordering::SeqCst);
            }
        }
        self.clock.advance(self.plug.latency.load(Ordering::SeqCst));
        let hook = lock(&self.plug.on_request).take_if(|(prefix, _)| request.starts_with(prefix));
        if let Some((_, mut hook)) = hook {
            hook();
        }
        if self.plug.vusb.load(Ordering::SeqCst) {
            let busy = self.plug.busy.load(Ordering::SeqCst);
            if busy {
                let mut packets = lock(&self.plug.packets);
                if packets.len().is_multiple_of(32) {
                    packets.extend_from_slice(&request[..8]);
                }
                self.clock.advance(WRITE_WAIT_MS);
                return Err(HidError::Backend("Connection timed out".into()));
            }
            for packet in request.chunks(8) {
                let whole = {
                    let mut packets = lock(&self.plug.packets);
                    packets.extend_from_slice(packet);
                    (packets.len() == 32).then(|| std::mem::take(&mut *packets))
                };
                if let Some(whole) = whole {
                    let mut r = Report::default();
                    r.copy_from_slice(&whole);
                    lock(&self.plug.log).push(r);
                    let answer = self.answer(r);
                    lock(&self.answers).extend(answer);
                }
            }
            return Ok(data.len());
        }
        if self.plug.busy.load(Ordering::SeqCst) {
            let mut kept = lock(&self.plug.kept);
            if kept.len() >= CAPACITY {
                self.clock.advance(WRITE_WAIT_MS);
                return Err(HidError::Backend("Connection timed out".into()));
            }
            lock(&self.plug.log).push(request);
            kept.push(request);
            return Ok(data.len());
        }
        self.catch_up();
        lock(&self.plug.log).push(request);
        if !self.plug.silent.load(Ordering::SeqCst) {
            let answer = self.answer(request);
            lock(&self.answers).extend(answer);
        }
        Ok(data.len())
    }

    fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, HidError> {
        self.catch_up();
        let Some(answer) = lock(&self.answers).pop_front() else {
            // A read that does not wait finds only what has arrived.
            if timeout_ms == 0 {
                return Ok(0);
            }
            self.clock.advance(u64::try_from(timeout_ms).unwrap_or_default());
            if let Some(hook) = lock(&self.plug.on_timeout).as_mut() {
                hook();
            }
            return Ok(0);
        };
        buf[..answer.len()].copy_from_slice(&answer);
        Ok(answer.len())
    }
}

impl HidBackend for Wire {
    fn enumerate(&self) -> Result<Vec<RawDeviceInfo>, HidError> {
        Ok(self
            .plugs
            .iter()
            .filter(|p| p.listed.load(Ordering::SeqCst))
            .map(|p| RawDeviceInfo {
                path: p.path.clone(),
                vendor_id: 9,
                product_id: 9,
                serial_number: Some("vial:f64c2b3c".into()),
                product: Some("Twin".into()),
            })
            .collect())
    }

    fn open_path(&self, path: &CString) -> Result<Arc<dyn HidHandle>, HidError> {
        let plug = self.plugs.iter().find(|p| &p.path == path).ok_or(HidError::NotOpen)?;
        if plug.refuses.load(Ordering::SeqCst) {
            return Err(HidError::Backend("the path cannot be opened".into()));
        }
        lock(&plug.device).open();
        plug.dead.store(false, Ordering::SeqCst);
        Ok(Arc::new(Handle { clock: self.clock.clone(), plug: plug.clone(), answers: Mutex::default() }))
    }
}

/// The service over the wire, with the places of its keyboards, which the
/// system of the test would not tell.
struct Ports {
    hid: HidService,
    plugs: Vec<Arc<Plug>>,
}

impl DevicePort for Ports {
    fn list_devices(&self) -> Result<Vec<Device>, HidError> {
        DevicePort::list_devices(&self.hid)
    }

    fn open_device(&self, device: &Device) -> Result<bool, HidError> {
        DevicePort::open_device(&self.hid, device)
    }

    fn close_device(&self) {
        DevicePort::close_device(&self.hid);
    }

    fn is_device_open(&self) -> Result<bool, HidError> {
        DevicePort::is_device_open(&self.hid)
    }

    fn send_receive(&self, data: &[u8], again: &mut dyn FnMut(u32) -> bool) -> Result<Report, HidError> {
        DevicePort::send_receive(&self.hid, data, again)
    }

    fn send(&self, data: &[u8]) -> Result<(), HidError> {
        DevicePort::send(&self.hid, data)
    }

    fn caught_up(&self) -> bool {
        DevicePort::caught_up(&self.hid)
    }

    fn probe_open(&self, device: &Device) -> Result<u32, HidError> {
        DevicePort::probe_open(&self.hid, device)
    }

    fn probe_send_receive(&self, id: u32, data: &[u8]) -> Result<Report, HidError> {
        DevicePort::probe_send_receive(&self.hid, id, data)
    }

    fn probe_close(&self, id: u32) {
        DevicePort::probe_close(&self.hid, id);
    }

    fn place(&self, device: &Device) -> Option<String> {
        let plug = self.plugs.iter().find(|p| p.path == device.path)?;
        lock(&plug.place).clone()
    }
}

/// A session over the wire.
pub struct Wired {
    pub clock: Arc<ManualClock>,
    pub plugs: Vec<Arc<Plug>>,
    pub files: Arc<FakeFiles>,
    pub app: Arc<FakeApp>,
    pub cloud: Arc<FakeCloud>,
    pub recorder: Arc<FakeRecorder>,
    pub session: SessionHandle,
    pub driver: Driver,
}

impl Wired {
    /// With `count` keyboards of one model plugged in.
    pub fn new(count: usize) -> Self {
        let clock = Arc::new(ManualClock::new(START_MS));
        let plugs: Vec<_> = (0..count)
            .map(|i| {
                Arc::new(Plug {
                    path: CString::new(format!("/dev/hidraw{i}")).unwrap_or_default(),
                    place: Mutex::default(),
                    device: Mutex::new(VirtualDevice::new()),
                    listed: AtomicBool::new(true),
                    silent: AtomicBool::new(false),
                    busy: AtomicBool::new(false),
                    kept: Mutex::default(),
                    vusb: Default::default(),
                    packets: Default::default(),
                    on_request: Default::default(),
                    busy_on: Mutex::default(),
                    latency: Default::default(),
                    no_echo: Default::default(),
                    ignored: Mutex::default(),
                    garbled: Mutex::default(),
                    dead: AtomicBool::new(false),
                    refuses: AtomicBool::new(false),
                    replaced: AtomicBool::new(false),
                    log: Mutex::default(),
                    on_timeout: Mutex::default(),
                })
            })
            .collect();
        let (files, app, cloud, recorder) =
            <(Arc<FakeFiles>, Arc<FakeApp>, Arc<FakeCloud>, Arc<FakeRecorder>)>::default();
        let (session, driver) = Driver::new(deps(&clock, &plugs, &files, &app, &cloud, &recorder));
        let mut wired = Self { clock, plugs, files, app, cloud, recorder, session, driver };
        wired.run();
        wired
    }

    pub fn deps(&self) -> SessionDeps {
        deps(&self.clock, &self.plugs, &self.files, &self.app, &self.cloud, &self.recorder)
    }

    /// The next launch: a new session on the same keyboards and stores.
    pub fn relaunch(&mut self) {
        let ticket = self.session.shutdown();
        self.answer(ticket);
        (self.session, self.driver) = Driver::new(self.deps());
        self.run();
    }

    pub fn run(&mut self) {
        self.driver.run_pending();
        self.session.queue().wait_idle();
    }

    pub fn advance(&mut self, ms: u64) {
        self.driver.advance(&self.clock, ms);
        self.session.queue().wait_idle();
    }

    pub fn snap(&self) -> Arc<Snapshot> {
        self.session.snapshot()
    }

    pub fn on(&self) -> KeyboardCommands<'_> {
        self.session.on(&self.snap())
    }

    pub fn answer<T>(&mut self, mut ticket: Ticket<T>) -> T {
        self.run();
        ticket.try_take().expect("an answer").expect("the session is open")
    }

    /// Runs command after command, without the timers, until `ticket` is
    /// answered. Returns the answer and the time that passed.
    pub fn time<T>(&mut self, mut ticket: Ticket<T>) -> (T, u64) {
        let start = self.clock.now_ms();
        for _ in 0..1_000 {
            if let Some(answer) = ticket.try_take() {
                return (answer.expect("the session is open"), self.clock.now_ms() - start);
            }
            self.driver.run_one();
            self.session.queue().wait_idle();
        }
        panic!("no answer");
    }

    pub fn connect_to(&mut self, plug: usize) {
        let device = self.snap().devices[plug].clone();
        let ticket = self.session.connect(device);
        assert_eq!(self.answer(ticket), Ok(()));
    }

    pub fn connect(&mut self) {
        self.connect_to(0);
    }

    pub fn disconnect(&mut self) {
        let ticket = self.on().disconnect();
        assert_eq!(self.answer(ticket), Ok(()));
    }

    pub fn keyboard(&self) -> Arc<Keyboard> {
        self.snap().keyboard.clone().expect("a keyboard")
    }

    pub fn finish_unlock(&mut self, plug: usize) {
        assert!(self.snap().unlock.is_some(), "no prompt is open");
        self.plugs[plug].hold_unlock_keys(true);
        self.advance(1_000);
        self.plugs[plug].hold_unlock_keys(false);
        self.run();
        assert!(self.snap().unlock.is_none());
    }
}

fn deps(
    clock: &Arc<ManualClock>,
    plugs: &[Arc<Plug>],
    files: &Arc<FakeFiles>,
    app: &Arc<FakeApp>,
    cloud: &Arc<FakeCloud>,
    recorder: &Arc<FakeRecorder>,
) -> SessionDeps {
    let wire = Wire { clock: clock.clone(), plugs: plugs.to_vec() };
    let (now, waiting, echo) = (clock.clone(), clock.clone(), clock.clone());
    let timing = Timing::new(
        move || now.now_ms(),
        move |d| waiting.advance(u64::try_from(d.as_millis()).unwrap_or_default()),
    );
    let hid = HidService::with_backend(Box::new(wire), VirtualDeviceMode::Off, timing);
    SessionDeps {
        clock: clock.clone(),
        device: Arc::new(Ports { hid, plugs: plugs.to_vec() }),
        files: files.clone(),
        app: app.clone(),
        cloud: cloud.clone(),
        recorder: recorder.clone(),
        sleep: Arc::new(move |d| echo.advance(u64::try_from(d.as_millis()).unwrap_or_default())),
        queue: KeyQueue::default(),
    }
}
