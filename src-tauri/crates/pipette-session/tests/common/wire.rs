// SPDX-License-Identifier: GPL-2.0-or-later
// Virtual keyboards behind the real HidService, so that its retries and its
// choice of interface are the ones in play: several keyboards of one model,
// a silent one, a dead handle and a log of what each was sent.

use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use pipette_hid::{HidBackend, HidError, HidHandle, HidService, RawDeviceInfo, Timing, VirtualDeviceMode};
use pipette_protocol::Report;
use pipette_session::*;
use pipette_virtual_device::VirtualDevice;

use super::{FakeApp, FakeCloud, FakeFiles, FakeRecorder, START_MS};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type Hook = Box<dyn FnMut() + Send>;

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
    answer: Mutex<Option<Report>>,
}

impl HidHandle for Handle {
    fn write(&self, data: &[u8]) -> Result<usize, HidError> {
        if self.plug.dead.load(Ordering::SeqCst) {
            return Err(HidError::Backend("dead handle".into()));
        }
        // The report id precedes the message.
        let mut request = Report::default();
        request.copy_from_slice(&data[1..]);
        lock(&self.plug.log).push(request);
        if !self.plug.silent.load(Ordering::SeqCst) {
            let answer = lock(&self.plug.device).handle_report(&request, self.clock.now_ms());
            let mut answer = answer.ok();
            // CMD_VIAL_GET_KEYBOARD_ID: the uid follows the protocol version.
            if let Some(answer) = &mut answer
                && self.plug.replaced.load(Ordering::SeqCst)
                && request.starts_with(&[0xfe, 0x00])
            {
                answer[4..12].copy_from_slice(&0x1111_1111_1111_1111_u64.to_le_bytes());
            }
            *lock(&self.answer) = answer;
        }
        Ok(data.len())
    }

    fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, HidError> {
        let Some(answer) = lock(&self.answer).take() else {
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
        Ok(Arc::new(Handle { clock: self.clock.clone(), plug: plug.clone(), answer: Mutex::new(None) }))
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
