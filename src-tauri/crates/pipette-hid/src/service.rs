// SPDX-License-Identifier: GPL-2.0-or-later
//! Device enumeration, connection and serialized 32-byte packet I/O.

use std::ffi::{CStr, CString};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pipette_protocol::{CMD_VIA_GET_PROTOCOL_VERSION, MSG_LEN, Report, pad_report};
use pipette_virtual_device::{VirtualDevice, VirtualDeviceController, VirtualDeviceMode};

use crate::backend::{HidBackend, HidHandle, RawDeviceInfo};
use crate::constants::{
    HID_OPEN_RETRY_COUNT, HID_OPEN_RETRY_DELAY_MS, HID_REPORT_ID, HID_RETRY_COUNT, HID_RETRY_DELAY_MS,
    HID_TIMEOUT_MS,
};
use crate::device_info::DeviceInfo;
use crate::error::HidError;
use crate::hidapi_backend::HidapiBackend;
use crate::owed::Owed;
use crate::packet_log::{Direction, log_packet, packet_logging_from_env};
use crate::probe::ProbeSlot;
use crate::timing::Timing;
use crate::virtual_backend::{DeviceBackends, VirtualBackend};
use pipette_fifo::FifoLock;

const READ_BUFFER_LEN: usize = 256;

/// A write that failed after this long timed out: the keyboard is not taking
/// reports (hidraw waits 5 s, hidapi on Windows 1 s). One to a handle that
/// has gone fails at once.
const WRITE_TIMED_OUT_MS: u64 = 500;

/// The most reports read away at once, so a device that keeps sending cannot
/// hold a request up for ever.
const DRAIN_LIMIT: usize = 64;

type Packet = [u8; MSG_LEN + 1];

/// One listed Vial interface. Keyboards of one model can have the same ids
/// and serial number; only the path tells them apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interface {
    pub info: DeviceInfo,
    pub path: CString,
}

impl Interface {
    /// Whether `raw` is this interface: a path can be taken over by another
    /// device once its own has gone.
    fn is(&self, raw: &RawDeviceInfo) -> bool {
        raw.path == self.path
            && raw.vendor_id == self.info.vendor_id
            && raw.product_id == self.info.product_id
            && raw.serial_number.as_deref().unwrap_or_default() == self.info.serial_number
    }
}

struct OpenDevice {
    handle: Arc<dyn HidHandle>,
    path: CString,
}

/// One per process. Every method takes `&self` and blocks; call it from a
/// worker thread, not an async executor.
pub struct HidService {
    backend: DeviceBackends,
    controller: VirtualDeviceController,
    timing: Timing,
    /// The one open device, real or virtual.
    open_device: Mutex<Option<OpenDevice>>,
    /// Serializes send/send_receive in arrival order.
    io_queue: FifoLock,
    /// Whether every report sent and received is logged (`VIAL_DEBUG_HID`).
    log_packets: bool,
    /// The temporary handle of a probe, next to the main connection.
    probe: ProbeSlot,
    /// The answers each keyboard still owes. A request to one that owes any
    /// is not sent until it has caught up. Kept across a close and open, as
    /// the keyboard's queue is, and dropped when the keyboard goes.
    owed: Owed,
    /// Numbers the questions whether the keyboard has caught up.
    catch_ups: AtomicU64,
}

/// How asking a keyboard to catch up ended.
enum CatchUp {
    /// Everything sent before has been answered.
    Done,
    /// Nothing has come for the time of one answer.
    Quiet,
    /// The keyboard takes no more reports.
    Full,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A read that is exactly one report long plus a leading report ID 0 has the
/// ID stripped (some platforms include it); anything else is zero-padded or
/// truncated to MSG_LEN.
fn normalize_response(buf: &[u8]) -> Report {
    if buf.len() == MSG_LEN + 1 && buf[0] == HID_REPORT_ID {
        return pad_report(&buf[1..]);
    }
    pad_report(buf)
}

/// Logs why a device could not be opened, so the cause is not lost behind
/// the message the renderer shows.
fn log_open_failure(vendor_id: u16, product_id: u16, err: &HidError) {
    log::error!("Failed to open HID device 0x{vendor_id:04x}:0x{product_id:04x}: {err}");
}

/// Reads one report, waiting `timeout_ms`; `None` when none has come.
fn read_once(handle: &dyn HidHandle, timeout_ms: i32) -> Result<Option<Report>, HidError> {
    // Larger than any report, so the length read is the report's own length
    // and normalize_response sees what the device sent.
    let mut buf = [0u8; READ_BUFFER_LEN];
    match handle.read_timeout(&mut buf, timeout_ms)? {
        0 => Ok(None),
        read => Ok(Some(normalize_response(&buf[..read]))),
    }
}

/// Whether `report` holds the start of `question` at a later packet of 8
/// bytes: the keyboard took the question after bytes it had kept.
fn moved_along(report: &Report, question: &Report) -> bool {
    [8, 16, 24].iter().any(|&at| report[at..] == question[..MSG_LEN - at])
}

/// Report ID 0 followed by the zero-padded 32-byte report.
fn packet(data: &[u8]) -> Packet {
    let mut packet = [0u8; MSG_LEN + 1];
    packet[0] = HID_REPORT_ID;
    packet[1..].copy_from_slice(&pad_report(data));
    packet
}

impl HidService {
    /// Real hardware through hidapi, with the virtual keyboard per `mode`
    /// (resolve it once at startup, e.g. with [`VirtualDeviceMode::from_env`]).
    pub fn new(mode: VirtualDeviceMode) -> Self {
        Self::build(Box::new(HidapiBackend::new()), mode, Timing::system())
    }

    /// `hardware` in place of hidapi and `timing` in place of the system
    /// clock and real retry delays.
    #[cfg(any(test, feature = "test-util"))]
    pub fn with_backend(hardware: Box<dyn HidBackend>, mode: VirtualDeviceMode, timing: Timing) -> Self {
        Self::build(hardware, mode, timing)
    }

    fn build(hardware: Box<dyn HidBackend>, mode: VirtualDeviceMode, timing: Timing) -> Self {
        let device = Arc::new(Mutex::new(VirtualDevice::new()));
        let controller = VirtualDeviceController::new(Arc::clone(&device));
        let virtual_device = VirtualBackend::new(device, timing.clone());
        Self {
            backend: DeviceBackends::new(hardware, virtual_device, mode),
            controller,
            timing,
            open_device: Mutex::new(None),
            io_queue: FifoLock::default(),
            log_packets: packet_logging_from_env(),
            probe: ProbeSlot::default(),
            owed: Owed::default(),
            catch_ups: AtomicU64::new(0),
        }
    }

    /// Turns the packet logs on or off, whatever `VIAL_DEBUG_HID` says.
    #[cfg(any(test, feature = "test-util"))]
    pub fn with_packet_logging(mut self, enabled: bool) -> Self {
        self.log_packets = enabled;
        self
    }

    /// The controller of the virtual keyboard (key presses, unlock counter,
    /// reset), for tests and development tools.
    pub fn virtual_device(&self) -> VirtualDeviceController {
        self.controller.clone()
    }

    /// Vial interfaces (usage page 0xFF60, usage 0x61). In `Only` mode just
    /// the virtual device, without enumerating hardware; in `Append` mode the
    /// virtual device is appended after the real ones.
    pub fn list_devices(&self) -> Result<Vec<DeviceInfo>, HidError> {
        Ok(self.enumerate()?.into_iter().map(DeviceInfo::from).collect())
    }

    fn enumerate(&self) -> Result<Vec<RawDeviceInfo>, HidError> {
        let listed = self.backend.enumerate()?;
        self.owed.keep(&listed.iter().map(|d| d.path.as_c_str()).collect::<Vec<_>>());
        Ok(listed)
    }

    /// Close whatever is open, then open the first Vial interface matching
    /// `vendor_id`/`product_id`. Returns `Ok(false)` when none is present.
    /// Opening is retried (transient failures happen on every platform);
    /// the last error is returned. A failed enumeration and the last failed
    /// attempt are logged.
    pub fn open_device(&self, vendor_id: u16, product_id: u16) -> Result<bool, HidError> {
        self.close_device();

        let found = self.backend.find(vendor_id, product_id).inspect_err(|err| {
            log_open_failure(vendor_id, product_id, err);
        })?;
        let Some(RawDeviceInfo { path, .. }) = found else {
            return Ok(false);
        };
        self.open_found(path, vendor_id, product_id)
    }

    /// The interfaces of [`HidService::list_devices`] with their paths.
    pub fn list_interfaces(&self) -> Result<Vec<Interface>, HidError> {
        let listed = self.enumerate()?;
        Ok(listed
            .into_iter()
            .map(|raw| Interface { path: raw.path.clone(), info: DeviceInfo::from(raw) })
            .collect())
    }

    /// [`HidService::open_device`] on exactly this interface: `Ok(false)`
    /// when its path is gone or now belongs to a device with other ids.
    pub fn open_interface(&self, interface: &Interface) -> Result<bool, HidError> {
        self.close_device();

        let (vendor_id, product_id) = (interface.info.vendor_id, interface.info.product_id);
        let listed = self.backend.enumerate().inspect_err(|err| {
            log_open_failure(vendor_id, product_id, err);
        })?;
        if !listed.iter().any(|raw| interface.is(raw)) {
            self.owed.settled(&interface.path);
            return Ok(false);
        }
        self.open_found(interface.path.clone(), vendor_id, product_id)
    }

    /// Opens `path`, trying again on failure.
    fn open_found(&self, path: CString, vendor_id: u16, product_id: u16) -> Result<bool, HidError> {
        let mut attempt = 0;
        loop {
            match self.backend.open_path(&path) {
                Ok(handle) => {
                    let mut open_device = lock(&self.open_device);
                    // A probe that opened this interface while it was not yet
                    // the main connection would share the device with it.
                    self.probe.close_path(&path);
                    *open_device = Some(OpenDevice { handle, path });
                    return Ok(true);
                }
                Err(err) => {
                    attempt += 1;
                    if attempt >= HID_OPEN_RETRY_COUNT {
                        log_open_failure(vendor_id, product_id, &err);
                        return Err(err);
                    }
                    (self.timing.sleep)(Duration::from_millis(HID_OPEN_RETRY_DELAY_MS));
                }
            }
        }
    }

    pub fn close_device(&self) {
        if let Some(device) = lock(&self.open_device).take() {
            device.handle.close();
        }
    }

    /// Send one report (zero-padded to 32 bytes) and wait for the response.
    /// Requests are served one at a time in arrival order. A read that times
    /// out is retried (write included) up to HID_RETRY_COUNT times. A write
    /// that times out ends the request with [`HidError::ReadTimeout`]: the
    /// keyboard is busy, not gone. Any other error fails at once.
    ///
    /// The response is that of this report: what lay in the input is read
    /// away first, and after a report went unanswered the keyboard is first
    /// asked a question only this call can know the answer to, everything
    /// before which is read away. The report is not written until then.
    pub fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        self.send_receive_while(data, &mut |_| true)
    }

    /// [`HidService::send_receive`], asking `again` after each timeout, with
    /// the attempts made so far, whether to send once more. A caller that
    /// has stopped waiting ends the retries with `false`.
    pub fn send_receive_while(
        &self,
        data: &[u8],
        again: &mut dyn FnMut(u32) -> bool,
    ) -> Result<Report, HidError> {
        self.exchange(data, |handle, path, packet| {
            let mut behind = self.owed.behind(path) || self.owed.distrusted(path);
            self.drain(handle, path)?;
            for attempt in 0..HID_RETRY_COUNT {
                if behind {
                    match self.catch_up(handle, path)? {
                        CatchUp::Done => behind = false,
                        CatchUp::Quiet => {}
                        CatchUp::Full => break,
                    }
                }
                if !behind {
                    if !self.write(handle, path, packet)? {
                        break;
                    }
                    self.owed.wrote(path);
                    // A report written twice is answered twice, and the
                    // second answer stays owed.
                    if let Some(report) = self.read(handle, path, HID_TIMEOUT_MS)? {
                        log_packet(self.log_packets, Direction::Rx, &report);
                        return Ok(report);
                    }
                }
                if attempt + 1 == HID_RETRY_COUNT || !again(attempt + 1) {
                    break;
                }
                (self.timing.sleep)(Duration::from_millis(HID_RETRY_DELAY_MS));
            }
            Err(HidError::ReadTimeout)
        })
    }

    /// Reads one report and takes it off what the keyboard owes.
    fn read(&self, handle: &dyn HidHandle, path: &CStr, timeout_ms: i32) -> Result<Option<Report>, HidError> {
        let report = read_once(handle, timeout_ms)?;
        if let Some(report) = &report {
            self.owed.read(path, report);
        }
        Ok(report)
    }

    /// Reads away, without waiting, what lies in the input: none of it can
    /// answer a report not yet written.
    fn drain(&self, handle: &dyn HidHandle, path: &CStr) -> Result<(), HidError> {
        for _ in 0..DRAIN_LIMIT {
            if self.read(handle, path, 0)?.is_none() {
                break;
            }
        }
        Ok(())
    }

    /// Writes `packet`; `false` when the write timed out.
    fn write(&self, handle: &dyn HidHandle, path: &CStr, packet: &Packet) -> Result<bool, HidError> {
        let started = (self.timing.now_ms)();
        match handle.write(packet) {
            Ok(_) => Ok(true),
            Err(err) if (self.timing.now_ms)().saturating_sub(started) >= WRITE_TIMED_OUT_MS => {
                log::warn!("The keyboard did not take a report: {err}");
                self.owed.unsure(path);
                Ok(false)
            }
            Err(err) => Err(err),
        }
    }

    /// Asks for the protocol version with a number of its own behind it, and
    /// reads away everything up to that answer: the keyboard answers in the
    /// order asked, so nothing written before is still to come then. The
    /// question changes nothing on the keyboard.
    ///
    /// A firmware that does not send the number back has caught up once as
    /// many answers have come as were owed, or after three questions in a row
    /// each answered, and then nothing for the time of two. The last answer
    /// must be that of the version. Where the count is reached without one,
    /// or an answer holds the question moved along (a keyboard that kept part
    /// of an earlier report, as V-USB does of a write that timed out),
    /// nothing more is written to the keyboard: what it would take it for is
    /// unknown.
    fn catch_up(&self, handle: &dyn HidHandle, path: &CStr) -> Result<CatchUp, HidError> {
        if self.owed.distrusted(path) {
            // As a keyboard that says nothing.
            (self.timing.sleep)(Duration::from_millis(u64::from(HID_TIMEOUT_MS.unsigned_abs())));
            return Ok(CatchUp::Quiet);
        }
        let mut question = [0u8; MSG_LEN];
        question[0] = CMD_VIA_GET_PROTOCOL_VERSION;
        // Bytes 1 and 2 take the version; the rest tells this question from
        // every other, one of an earlier run included.
        question[3..11].copy_from_slice(&(self.timing.now_ms)().to_le_bytes());
        question[11..19].copy_from_slice(&self.catch_ups.fetch_add(1, Ordering::SeqCst).to_le_bytes());
        question[19..23].copy_from_slice(b"sync");
        if !self.write(handle, path, &packet(&question))? {
            return Ok(CatchUp::Full);
        }
        self.owed.asked(path, question);
        let (mut quiet, mut last) = (0, None::<Report>);
        for _ in 0..DRAIN_LIMIT {
            if let Some(report) = read_once(handle, HID_TIMEOUT_MS)? {
                if self.owed.read(path, &report) {
                    return Ok(CatchUp::Done);
                }
                if moved_along(&report, &question) {
                    log::warn!("The keyboard is out of step with what it is sent");
                    self.owed.distrust(path);
                    return Ok(CatchUp::Quiet);
                }
                (quiet, last) = (0, Some(report));
                continue;
            }
            let count = self.owed.count(path);
            let version = last.is_some_and(|r| r[0] == CMD_VIA_GET_PROTOCOL_VERSION && r[1..3] != [0, 0]);
            if count != 0 && !version {
                break;
            }
            quiet += 1;
            if quiet < 2 {
                continue;
            }
            if !version {
                log::warn!("The keyboard answers, but not what it was asked last");
                self.owed.distrust(path);
            } else if count == 0 || self.owed.quiet_answer(path) >= 3 {
                self.owed.settled(path);
                return Ok(CatchUp::Done);
            }
            return Ok(CatchUp::Quiet);
        }
        self.owed.unanswered(path);
        if last.is_some() {
            log::warn!("The keyboard answers, but not what it was asked last");
        }
        Ok(CatchUp::Quiet)
    }

    /// Looks into the input, without sending or waiting, for the answer to
    /// the question whether the open keyboard has caught up; `true` when it
    /// was found just now.
    pub fn caught_up(&self) -> bool {
        let _turn = self.io_queue.acquire();
        let Some((handle, path)) = self.open_handle() else { return false };
        if !self.owed.open_question(&path) {
            return false;
        }
        for _ in 0..DRAIN_LIMIT {
            match read_once(handle.as_ref(), 0) {
                Ok(Some(report)) if self.owed.read(&path, &report) => return true,
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => break,
            }
        }
        false
    }

    fn open_handle(&self) -> Option<(Arc<dyn HidHandle>, CString)> {
        lock(&self.open_device).as_ref().map(|d| (Arc::clone(&d.handle), d.path.clone()))
    }

    /// Send one report without waiting for a response, in the same queue as
    /// [`HidService::send_receive`].
    pub fn send(&self, data: &[u8]) -> Result<(), HidError> {
        self.exchange(data, |handle, path, packet| {
            if self.owed.distrusted(path) {
                return Err(HidError::ReadTimeout);
            }
            handle.write(packet)?;
            self.owed.wrote(path);
            Ok(())
        })
    }

    /// True while a device is open and still enumerated. A device that has
    /// disappeared is closed.
    pub fn is_device_open(&self) -> Result<bool, HidError> {
        let Some(path) = lock(&self.open_device).as_ref().map(|d| d.path.clone()) else {
            return Ok(false);
        };
        let present = self.backend.is_present(&path)?;
        if !present {
            self.close_device();
            self.owed.settled(&path);
        }
        Ok(present)
    }

    /// Opens the first Vial interface on real hardware with this VID/PID that
    /// is not the main connection — and, when `serial_number` is given and
    /// not empty, whose serial number is exactly that — as the probe handle,
    /// closing any probe handle open before. Returns the new handle's id.
    /// The virtual keyboard is never a candidate, and hardware is searched
    /// even when the device list shows only the virtual keyboard. One
    /// attempt, nothing logged.
    ///
    /// The main connection's state stays locked from reading its path until
    /// the probe handle is in place; together with [`HidService::open_device`]
    /// closing a probe on the interface it opens, the probe and the main
    /// connection never hold the same interface.
    ///
    /// A [`HidService::close_probe`] while this runs (the page that asked
    /// for the probe is going away) wins: the new handle is closed at once
    /// and the open fails with [`HidError::ProbeNotOpen`].
    pub fn probe_open(
        &self,
        vendor_id: u16,
        product_id: u16,
        serial_number: Option<&str>,
    ) -> Result<u32, HidError> {
        let serial_number = serial_number.filter(|s| !s.is_empty());
        self.open_probe(|d| {
            d.vendor_id == vendor_id
                && d.product_id == product_id
                && serial_number.is_none_or(|s| d.serial_number.as_deref().unwrap_or_default() == s)
        })
    }

    /// [`HidService::probe_open`] on exactly this interface.
    pub fn probe_open_interface(&self, interface: &Interface) -> Result<u32, HidError> {
        self.open_probe(|d| interface.is(d))
    }

    /// The probe handle on the first hardware interface `wanted` takes that
    /// is not the main connection.
    fn open_probe(&self, wanted: impl Fn(&RawDeviceInfo) -> bool) -> Result<u32, HidError> {
        let epoch = self.probe.epoch();
        self.probe.close(None);
        let open_device = lock(&self.open_device);
        let main_path = open_device.as_ref().map(|d| &d.path);
        let hardware = self.backend.hardware();
        let target = hardware
            .enumerate()?
            .into_iter()
            .find(|d| main_path != Some(&d.path) && wanted(d))
            .ok_or(HidError::ProbeTargetNotFound)?;
        let handle = hardware.open_path(&target.path)?;
        self.probe.replace(handle, target.path, epoch).ok_or(HidError::ProbeNotOpen)
    }

    /// Sends one report (zero-padded to 32 bytes) over the probe handle `id`
    /// and reads the response once, waiting HID_TIMEOUT_MS; an empty read is
    /// [`HidError::ProbeReadTimeout`]. The response is that of this report, as
    /// with [`HidService::send_receive`].
    /// No retries and no packet logs; probe requests do not queue behind the
    /// main connection's.
    pub fn probe_send_receive(&self, id: u32, data: &[u8]) -> Result<Report, HidError> {
        if data.len() > MSG_LEN {
            return Err(HidError::DataTooLong { max: MSG_LEN });
        }
        let (handle, path) = self.probe.handle(id).ok_or(HidError::ProbeNotOpen)?;
        let handle = handle.as_ref();
        let behind = self.owed.behind(&path) || self.owed.distrusted(&path);
        self.drain(handle, &path)?;
        if behind && !matches!(self.catch_up(handle, &path)?, CatchUp::Done) {
            return Err(HidError::ProbeReadTimeout);
        }
        if !self.write(handle, &path, &packet(data))? {
            return Err(HidError::ProbeReadTimeout);
        }
        self.owed.wrote(&path);
        self.read(handle, &path, HID_TIMEOUT_MS)?.ok_or(HidError::ProbeReadTimeout)
    }

    /// Closes the probe handle `id`; nothing when it is no longer the open one.
    pub fn probe_close(&self, id: u32) {
        self.probe.close(Some(id));
    }

    /// Closes the probe handle, whichever is open, and makes every probe
    /// being opened now fail (when the page loads again, and at quit).
    pub fn close_probe(&self) {
        self.probe.supersede();
    }

    /// Length check, then `io` on the open device's handle with the framed
    /// packet, inside the I/O queue, logging the report as sent. The handle
    /// is pinned for the whole exchange, retries included: open and close
    /// replace it outside the queue.
    fn exchange<R>(
        &self,
        data: &[u8],
        io: impl FnOnce(&dyn HidHandle, &CStr, &Packet) -> Result<R, HidError>,
    ) -> Result<R, HidError> {
        if data.len() > MSG_LEN {
            return Err(HidError::DataTooLong { max: MSG_LEN });
        }
        let _turn = self.io_queue.acquire();
        let (handle, path) = self.open_handle().ok_or(HidError::NotOpen)?;
        let packet = packet(data);
        // Once per request, retries included, without the report ID.
        log_packet(self.log_packets, Direction::Tx, &packet[1..]);
        io(handle.as_ref(), &path, &packet)
    }
}
