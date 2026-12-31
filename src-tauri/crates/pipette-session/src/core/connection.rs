// SPDX-License-Identifier: GPL-2.0-or-later
//! Connecting, disconnecting, losing a keyboard and watching the device list
//! (`useDeviceConnection.ts` and `useDeviceLifecycle.ts`).

use std::sync::Arc;
use std::sync::atomic::Ordering;

use pipette_js_json::Value;
use pipette_layout::KeyboardLayout;
use pipette_protocol::{CMD_VIA_VIAL_PREFIX, CMD_VIAL_GET_UNLOCK_STATUS, CMD_VIAL_LOCK, pad_report};
use pipette_vial::{
    Definition, LoadEvent, LoadFailure, MAX_COMPRESSED_SIZE, ProbeResult, Protocol, Transport,
    decompress_definition, load_keyboard, run_probe_sequence,
};

use super::link::{Link, Policy, ProbeLink};
use super::matrix::MatrixState;
use super::unlock::UnlockState;
use super::{
    Conn, Core, DEVICE_POLL_INTERVAL_MS, EditError, EditResult, MAX_FAILED_REQUESTS, REOPEN_AFTER,
    protocol_of, quiet_wait,
};
use crate::keyboard::{Keyboard, Mode, geometry, layout_of, probe_geometry};
use crate::ports::Device;
use crate::recording::Recording;
use crate::restore::LastDevice;
use crate::snapshot::{ConnectStage, ConnectionError};
use crate::ticket::{Reply, ticket};

type ConnectReply = Reply<Result<(), ConnectionError>>;

/// A wait between two device polls longer than this is one the computer slept
/// through, not the owner's work.
const SLEPT_MS: u64 = 5 * DEVICE_POLL_INTERVAL_MS;

/// What the prompt of a keyboard not read yet shows.
struct Sequence {
    keys: Vec<(u8, u8)>,
    layout: Option<Arc<KeyboardLayout>>,
}

/// The layout of the open keyboard's definition, which answers during an
/// unlock sequence too.
fn read_layout<T: Transport>(protocol: &Protocol<T>) -> Option<Arc<KeyboardLayout>> {
    let size = protocol.get_definition_size().ok()?;
    if usize::try_from(size).ok()? > MAX_COMPRESSED_SIZE {
        return None;
    }
    let json = decompress_definition(&protocol.get_definition_raw(size).ok()?)?;
    let definition = Definition::from_json(json).ok()?;
    layout_of(&definition.value).ok().map(Arc::new)
}

impl Core {
    /// Opens and reads a keyboard. The reply comes once it is ready, after
    /// its cloud copies were waited for.
    pub(crate) fn connect(&mut self, device: Device, reply: ConnectReply) {
        if self.shared.aborting() {
            reply.send(Err(ConnectionError::Cancelled));
            return;
        }
        if !matches!(self.conn, Conn::Idle) {
            reply.send(Err(ConnectionError::Busy));
            return;
        }
        self.restore.give_up();
        self.error = None;
        self.forget_failures();
        self.begin_connection();
        self.conn = Conn::Connecting { device: device.clone(), stage: ConnectStage::Opening, reply };
        self.publish_now();

        if !matches!(self.deps.device.open_device(&device), Ok(true)) {
            self.fail_connect(ConnectionError::DeviceOpenFailed);
            return;
        }
        if !self.unlock_first() {
            self.load_connected();
        }
    }

    /// Opens the prompt when the keyboard was left in an unlock sequence: it
    /// answers little until that is finished, and is read then.
    fn unlock_first(&mut self) -> bool {
        let Some(Sequence { keys, layout }) = self.sequence_under_way() else { return false };
        self.stage(ConnectStage::Unlocking);
        self.prompt_to_connect(keys, layout);
        true
    }

    /// Set when the keyboard was left in an unlock sequence.
    fn sequence_under_way(&self) -> Option<Sequence> {
        let link = Link::new(
            Arc::clone(&self.deps.device),
            Arc::clone(&self.shared),
            Arc::clone(&self.deps.clock),
            Policy::Read,
        );
        // Read raw: a keyboard without the command echoes it, which would
        // parse as a sequence.
        let status = link.send_receive(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_GET_UNLOCK_STATUS]).ok()?;
        if status[0] > 1 || status[1] != 1 {
            return None;
        }
        let protocol = protocol_of(&self.deps, &self.shared, Policy::Read);
        let keys = protocol.get_unlock_status().map(|s| s.keys).unwrap_or_default();
        Some(Sequence { keys, layout: read_layout(&protocol) })
    }

    /// Reads the keyboard being connected.
    pub(crate) fn load_connected(&mut self) {
        let Conn::Connecting { device, .. } = &self.conn else { return };
        let device = device.clone();
        match self.load(&device) {
            Ok((keyboard, false)) => self.loaded(&device, keyboard),
            // What was read may be echoes of a sequence whose status could
            // not be read at the start.
            Ok((keyboard, true)) => {
                if !self.unlock_first() {
                    self.loaded(&device, keyboard);
                }
            }
            Err(error) => {
                if !self.unlock_first() {
                    self.connect_failed(error);
                }
            }
        }
    }

    pub(crate) fn connect_failed(&mut self, error: ConnectionError) {
        if self.shared.quit.load(Ordering::SeqCst) {
            self.teardown(ConnectionError::Cancelled);
        } else if !self.shared.aborting() {
            // A failed load keeps the remembered keyboard. A disconnect that
            // cut the load short locks and closes when its turn comes.
            self.lock_device();
            self.fail_connect(error);
        }
    }

    fn fail_connect(&mut self, error: ConnectionError) {
        self.teardown(error);
        self.error = Some(error);
    }

    /// The keyboard, and whether the status it gave leaves a sequence
    /// possible.
    fn load(&mut self, device: &Device) -> Result<(Keyboard, bool), ConnectionError> {
        let protocol = protocol_of(&self.deps, &self.shared, Policy::Read);
        let loaded = load_keyboard(&protocol, &geometry, &mut |event| match event {
            LoadEvent::Phase(phase) => self.stage(ConnectStage::Loading(phase)),
            // The download starts beside the rest of the load.
            LoadEvent::Uid(uid) => self.start_connect_download(uid),
        });
        let loaded = loaded.map_err(|err| {
            log::error!("Loading {} failed: {err}", device.info.product_name);
            match err.reason {
                LoadFailure::NotVial => ConnectionError::NotVialCompatible,
                LoadFailure::LoadFailed => ConnectionError::DeviceLoadFailed,
            }
        })?;
        let in_sequence = loaded.unlock_status.as_ref().is_none_or(|s| s.in_progress);
        let keyboard = Keyboard::from_loaded(&loaded).map_err(|_| ConnectionError::DeviceLoadFailed)?;
        Ok((keyboard, in_sequence))
    }

    fn loaded(&mut self, device: &Device, keyboard: Keyboard) {
        let uid = keyboard.uid();
        self.keyboard = Some(Arc::new(keyboard));
        self.dirty = true;

        // A keyboard that never saves a keymap still gets a name.
        let files = Arc::clone(&self.deps.files);
        let (name_uid, name) = (uid.clone(), device.info.product_name.clone());
        drop(self.deps.queue.submit(&uid, move || files.name_if_missing(&name_uid, &name)));
        self.save_last_device(device);

        if self.sync.waiting_to_connect() {
            self.stage(ConnectStage::Syncing);
        } else {
            self.finish_connect();
        }
    }

    pub(crate) fn finish_connect(&mut self) {
        let Some(uid) = self.keyboard.as_ref().map(|k| k.uid()) else { return };
        self.apply_settings(&uid);
        match std::mem::replace(&mut self.conn, Conn::Idle) {
            Conn::Connecting { device, reply, .. } => {
                self.conn = Conn::Open { device, mode: Mode::Device };
                self.show_layer_names();
                reply.send(Ok(()));
            }
            other => self.conn = other,
        }
        self.dirty = true;
    }

    /// Shows the stage of the connect under way.
    pub(crate) fn stage(&mut self, next: ConnectStage) {
        if let Conn::Connecting { stage, .. } = &mut self.conn {
            *stage = next;
            self.publish_now();
        }
    }

    /// Publishes in the middle of a command.
    pub(crate) fn publish_now(&mut self) {
        self.dirty = true;
        self.publish();
    }

    fn save_last_device(&mut self, device: &Device) {
        let last = LastDevice::of(device, self.deps.device.place(device));
        // The config file is rewritten on every set.
        if self.deps.app.get("lastDevice").as_ref().and_then(LastDevice::from_value).as_ref() == Some(&last) {
            return;
        }
        if let Err(err) = self.deps.app.set("lastDevice", last.to_value()) {
            log::warn!("The last device could not be saved: {err}");
        }
    }

    fn clear_last_device(&mut self) {
        if matches!(self.deps.app.get("lastDevice"), None | Some(Value::Null)) {
            return;
        }
        if let Err(err) = self.deps.app.set("lastDevice", Value::Null) {
            log::warn!("The last device could not be cleared: {err}");
        }
    }

    fn lock_device(&mut self) {
        // A keyboard that says nothing is not waited for, and takes the lock
        // once it is free.
        let locked = if self.shared.silent.load(Ordering::SeqCst) > 0 {
            let lock = pad_report(&[CMD_VIA_VIAL_PREFIX, CMD_VIAL_LOCK]);
            self.deps.device.send(&lock).map_err(|err| err.to_string())
        } else {
            self.once.lock().map_err(|err| err.to_string())
        };
        if let Err(err) = locked {
            log::info!("The keyboard could not be locked: {err}");
        }
    }

    /// The keyboard of an open connection.
    pub(crate) fn connected_device(&self) -> Option<&Device> {
        match &self.conn {
            Conn::Open { device, mode: Mode::Device } => Some(device),
            _ => None,
        }
    }

    /// A connected keyboard is open or being opened.
    fn device_open(&self) -> bool {
        matches!(self.conn, Conn::Connecting { .. } | Conn::Open { mode: Mode::Device, .. })
    }

    /// The user's disconnect: locks and closes. Leaving a keyboard forgets it
    /// as the last one used; closing a file or a definition does not.
    pub(crate) fn disconnect(&mut self, reply: Reply<EditResult>) {
        if !matches!(self.conn, Conn::Idle) {
            let device_open = self.device_open();
            self.disconnecting = true;
            self.publish_now();
            if device_open {
                self.lock_device();
            }
            self.teardown(ConnectionError::Cancelled);
            self.disconnecting = false;
            self.error = None;
            if device_open {
                self.clear_last_device();
            }
        }
        reply.send(Ok(()));
    }

    /// Drops everything that belongs to the open keyboard or file. A connect
    /// under way is answered with `reason`.
    pub(crate) fn teardown(&mut self, reason: ConnectionError) {
        let device_open = self.device_open();
        let conn = std::mem::replace(&mut self.conn, Conn::Idle);
        if !self.step(Core::drop_unlock) {
            self.unlock = UnlockState::default();
        }
        if !self.step(Core::reset_matrix) {
            self.matrix = MatrixState::default();
        }
        let flushed = self.step(|core| {
            let now = core.deps.clock.now_ms();
            core.recording.set_target(None, core.deps.recorder.as_ref(), now);
        });
        // Held layer keys are tracked without recording too.
        let forgotten = self.step(|core| {
            let now = core.deps.clock.now_ms();
            core.recording.reset(core.deps.recorder.as_ref(), now);
            core.recording.set_base_layer(0);
        });
        if !(flushed && forgotten) {
            self.recording = Recording::new();
        }
        self.history.clear();
        if device_open {
            self.step(|core| core.deps.device.close_device());
        }
        self.forget_failures();
        self.shared.cut.store(false, Ordering::SeqCst);
        self.keyboard = None;
        self.file = None;
        // What could not be written is tried once more.
        self.shared.settings.flush_waiting();
        self.shared.settings.clear();
        self.reload_after_hold = false;
        self.sync.forget_keyboard();
        self.next_device_poll = self.mono() + DEVICE_POLL_INTERVAL_MS;
        self.dirty = true;
        if let Conn::Connecting { reply, .. } = conn {
            reply.send(Err(reason));
        }
    }

    fn forget_failures(&mut self) {
        self.shared.silent.store(0, Ordering::SeqCst);
        self.shared.broken.store(0, Ordering::SeqCst);
        self.handle_closed = false;
        self.reopened = false;
        self.reading = None;
        self.reload_at = 0;
        self.reload_tries = 0;
        self.shared.unconfirmed.store(false, Ordering::SeqCst);
        self.reopen_tries = 0;
        self.reopen_at = 0;
        self.ask_again_at = 0;
    }

    /// Sees to a handle that refused `refused` requests in a row, though its
    /// path is still listed: a connect under way is given up, and the path of
    /// an open keyboard is opened again. A keyboard that only says nothing, as
    /// one busy with a macro, is waited for.
    pub(crate) fn check_handle(&mut self, refused: u32) {
        if self.shared.aborting() {
            return;
        }
        let broken = self.shared.broken.load(Ordering::SeqCst);
        match self.conn {
            Conn::Connecting { .. } if broken >= MAX_FAILED_REQUESTS => {
                log::warn!("The keyboard cannot be reached and is given up");
                self.teardown(ConnectionError::Cancelled);
            }
            Conn::Open { mode: Mode::Device, .. }
                if (broken >= refused || self.handle_closed) && self.mono() >= self.reopen_at =>
            {
                self.reopen();
            }
            _ => {}
        }
    }

    /// Opens the keyboard's path again. It is the open keyboard when it gives
    /// the same uid; everything is kept when it also holds the same.
    fn reopen(&mut self) {
        let Some(device) = self.connected_device().cloned() else { return };
        let Some(uid) = self.keyboard.as_ref().map(|k| k.uid()) else { return };
        self.handle_closed = true;
        self.deps.device.close_device();
        let opened = match self.deps.device.open_device(&device) {
            // It has gone from the path.
            Ok(false) => return self.teardown(ConnectionError::Cancelled),
            Ok(true) => true,
            Err(_) => false,
        };
        match opened.then(|| self.once.get_keyboard_id().ok()).flatten() {
            Some(id) if id.uid == uid => self.reopened(),
            // Another keyboard is there only when it says so twice.
            Some(other) => match self.once.get_keyboard_id().ok() {
                Some(again) if again.uid == other.uid => {
                    log::warn!("Another keyboard is at the path of the open one");
                    self.teardown(ConnectionError::Cancelled);
                }
                Some(again) if again.uid == uid => self.reopened(),
                _ => self.reopen_later(),
            },
            None => self.reopen_later(),
        }
    }

    /// The open keyboard answers at the path again.
    fn reopened(&mut self) {
        // What it holds is read only out of an unlock sequence.
        if !self.read_lock_state() {
            return self.reopen_later();
        }
        let in_sequence = self.unlock.prompting() || self.in_sequence();
        if !in_sequence && !self.compare_reopened() {
            return self.reopen_later();
        }
        log::info!("The keyboard's path was opened again");
        self.forget_failures();
        self.reopened = in_sequence;
    }

    /// Nothing more goes to a handle that has not shown which keyboard it is
    /// on.
    pub(super) fn reopen_later(&mut self) {
        // A disconnect or quit under way locks over this handle.
        if self.shared.aborting() {
            return;
        }
        self.handle_closed = true;
        self.deps.device.close_device();
        self.reopen_tries += 1;
        self.reopen_at = self.mono() + quiet_wait(self.reopen_tries);
    }

    /// Whether the open keyboard is still where it was. With the handle closed
    /// until the path can be opened again, the list tells.
    fn still_there(&mut self) -> bool {
        match self.connected_device() {
            Some(device) if self.handle_closed => {
                let listed = self.deps.device.list_devices();
                listed.map_or(true, |devices| devices.iter().any(|d| d.path == device.path))
            }
            _ => matches!(self.deps.device.is_device_open(), Ok(true)),
        }
    }

    fn set_devices(&mut self, devices: Vec<Device>) {
        if *self.devices != devices {
            self.devices = Arc::new(devices);
            self.dirty = true;
        }
    }

    pub(crate) fn refresh_devices(&mut self) {
        match self.deps.device.list_devices() {
            Ok(devices) => self.set_devices(devices),
            Err(err) => {
                log::error!("Listing devices failed: {err}");
                self.error = Some(ConnectionError::DeviceListFailed);
                self.dirty = true;
            }
        }
    }

    /// While active, the list is read although a keyboard is open (the layout
    /// picker shows it).
    pub(crate) fn set_device_list_active(&mut self, active: bool) {
        self.device_list_active = active;
    }

    pub(crate) fn clear_error(&mut self) {
        self.dirty |= self.error.take().is_some();
    }

    /// One poll of the device list and of the open keyboard.
    pub(crate) fn device_tick(&mut self) {
        let now = self.mono();
        let gap = now.saturating_sub(std::mem::replace(&mut self.last_device_poll, now));
        if gap > SLEPT_MS {
            // The last keyboard was not looked for meanwhile.
            self.restore.postpone(gap - DEVICE_POLL_INTERVAL_MS);
        }
        // Enumerating USB devices disturbs the unlock countdown.
        if !self.unlock.prompting() {
            let first = !std::mem::replace(&mut self.device_list_read, true);
            let open = !matches!(self.conn, Conn::Idle);
            if first {
                self.refresh_devices();
            } else if self.device_list_active || !open {
                // Later failures would only flood the screen.
                if let Ok(devices) = self.deps.device.list_devices() {
                    self.set_devices(devices);
                }
            }
            if self.device_open() {
                if self.still_there() {
                    self.check_handle(REOPEN_AFTER);
                    self.check_answering();
                    self.settle_contents();
                } else {
                    self.teardown(ConnectionError::Cancelled);
                }
            }
        }
        if matches!(self.conn, Conn::Idle) && !self.shared.aborting() {
            let now = self.mono();
            let port = &self.deps.device;
            if let Some(device) = self.restore.on_devices(&self.devices, now, &|d| port.place(d)) {
                let (reply, _) = ticket();
                self.connect(device, reply);
            }
        }
    }

    /// Asks an idle keyboard for its status: a handle left dead by a replug
    /// at the same path only shows when something is sent. One that says
    /// nothing is asked less and less often.
    fn check_answering(&mut self) {
        let now = self.mono();
        let idle = now.saturating_sub(self.shared.last_answer.load(Ordering::SeqCst));
        let waiting = self.shared.silent.load(Ordering::SeqCst) > 0 && now < self.ask_again_at;
        if self.live()
            && !self.handle_closed
            && !waiting
            && idle >= DEVICE_POLL_INTERVAL_MS
            && !self.shared.aborting()
        {
            // The failures are counted by the link.
            drop(self.once.get_unlock_status());
            self.ask_again_at = match self.shared.silent.load(Ordering::SeqCst) {
                0 => 0,
                silent => self.mono() + quiet_wait(silent),
            };
        }
    }

    /// Reads another keyboard for the layout picker, between two operations
    /// of the open one.
    pub(crate) fn probe(&mut self, device: Device, reply: Reply<EditResult<Box<ProbeResult>>>) {
        // The other keyboard is read on a handle of its own, so a dummy or
        // file keyboard on screen will do as well.
        if self.mode().is_none() {
            reply.send(Err(EditError::NotSupported));
            return;
        }
        let job = move |core: &mut Core, gate: EditResult| {
            let result = gate.and_then(|()| {
                let link = ProbeLink::open(Arc::clone(&core.deps.device), Arc::clone(&core.shared), &device)
                    .map_err(EditError::device)?;
                run_probe_sequence(link, &probe_geometry).map(Box::new).map_err(EditError::device)
            });
            reply.send(result);
        };
        // Enumerating USB devices disturbs the unlock countdown. The other
        // keyboard itself takes commands whatever the open one is doing.
        if self.unlock.prompting() {
            self.wait_in_turn(job);
        } else {
            job(self, Ok(()));
        }
    }
}
