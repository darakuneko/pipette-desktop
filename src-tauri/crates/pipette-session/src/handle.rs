// SPDX-License-Identifier: GPL-2.0-or-later
//! What a user interface holds: a cheap handle that sends commands to the
//! session's owner and reads its latest snapshot.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use pipette_js_json::Object;
use pipette_keyboard_data::MacroAction;
use pipette_keyboard_data::apply::LayoutFile;
use pipette_keycodes::KeymapRewriteTable;
use pipette_vial::ProbeResult;

use crate::clock::{Clock, ManualClock};
use crate::core::sync_unit;
use crate::core::{
    Applied, ApplyError, BatchResult, BulkWriteError, Core, DynamicEntry, EditError, EditResult,
    EncoderWrite, EntriesResult, KeyWrite, LightingChange, Msg, RewriteRun, SessionDeps, SetKeysOptions,
    SyncReadiness,
};
use crate::history::{Direction, MaskPart};
use crate::keyboard::Slot;
use crate::ports::Device;
use crate::settings::{KeyQueue, PatchError, ReloadHold, SettingsChange};
use crate::shared::Shared;
use crate::snapshot::{ConnectionError, MatrixSample, Snapshot, TypingMode};
use crate::ticket::{Reply, Ticket, deferred, ticket};
use crate::typing_run::TypingRun;

fn send_quit(sender: &Sender<Msg>, quit: &AtomicBool) {
    quit.store(true, Ordering::SeqCst);
    // The session may have quit already.
    drop(sender.send(Box::new(Core::quit)));
}

/// Quits the session when the last handle is gone.
struct LastHandle {
    sender: Sender<Msg>,
    quit: Arc<AtomicBool>,
}

impl Drop for LastHandle {
    fn drop(&mut self) {
        send_quit(&self.sender, &self.quit);
    }
}

/// Cheap to clone; no method waits for the keyboard.
#[derive(Clone)]
pub struct SessionHandle {
    sender: Sender<Msg>,
    shared: Arc<Shared>,
    queue: KeyQueue,
    clock: Arc<dyn Clock>,
    _last: Arc<LastHandle>,
}

type OpenTicket = Ticket<Result<(), ConnectionError>>;

impl SessionHandle {
    /// The clock the session times by. Whatever gives a typing run its times
    /// besides the session takes them from it: monotonic times of another
    /// clock count from another start.
    pub fn clock(&self) -> Arc<dyn Clock> {
        Arc::clone(&self.clock)
    }

    fn call<T: Send + 'static>(
        &self,
        command: impl FnOnce(&mut Core, Reply<T>) + Send + 'static,
    ) -> Ticket<T> {
        let (reply, result) = deferred(&self.shared.outbox);
        // A session that has quit drops the reply, which the ticket reports.
        drop(self.sender.send(Box::new(move |core: &mut Core| command(core, reply))));
        result
    }

    fn tell(&self, command: impl FnOnce(&mut Core) + Send + 'static) {
        drop(self.sender.send(Box::new(command)));
    }

    /// Whether the app's window is off the screen with all it holds: the matrix
    /// is then read only for the recording.
    pub fn set_window_hidden(&self, hidden: bool) {
        self.tell(move |core| core.set_window_hidden(hidden));
    }

    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.shared.latest()
    }

    /// The commands on the keyboard or file that `snapshot` shows. After
    /// another has been opened they are refused.
    pub fn on(&self, snapshot: &Snapshot) -> KeyboardCommands<'_> {
        KeyboardCommands { session: self, generation: snapshot.generation, stop: None }
    }

    /// Calls `subscriber` with the new snapshots, one call at a time and never
    /// an older one after a newer; some may be skipped. It runs on the
    /// session's thread or on one that patches the settings. It must not wait
    /// on a ticket, and a handle it keeps stops the session from quitting
    /// with the last handle.
    pub fn subscribe(&self, subscriber: impl Fn(Arc<Snapshot>) + Send + Sync + 'static) -> u64 {
        self.shared.subscribe(Arc::new(subscriber))
    }

    /// Calls `subscriber` on the session's thread with every poll of the
    /// matrix, under the same rules.
    pub fn subscribe_matrix(&self, subscriber: impl Fn(&MatrixSample) + Send + Sync + 'static) -> u64 {
        self.shared.subscribe_matrix(Arc::new(subscriber))
    }

    pub fn unsubscribe(&self, id: u64) {
        self.shared.unsubscribe(id);
    }

    /// The queue of the keyboards' file writes, which the settings patches go
    /// through.
    pub fn queue(&self) -> &KeyQueue {
        &self.queue
    }

    /// Runs `task`, a write of the keyboard's files (a snapshot), on that
    /// queue, behind what the commands and patches sent before write. A patch
    /// sent afterwards may still be written first. `task` must not wait for a
    /// ticket of the session, whose owner waits for this queue to read a
    /// keyboard's settings.
    pub fn store_write<T: Send + 'static>(
        &self,
        uid: String,
        task: impl FnOnce() -> T + Send + 'static,
    ) -> Ticket<T> {
        self.call(move |core, reply| core.store_write(&uid, task, reply))
    }

    /// Changes fields of the settings of the keyboard `uid`: `null` removes
    /// one. See [`Self::change_settings`].
    pub fn patch_settings(&self, uid: &str, patch: Object) -> Ticket<Result<(), PatchError>> {
        self.change_settings(uid, SettingsChange::Fields(patch))
    }

    /// Changes settings of the keyboard `uid`. The open keyboard shows the
    /// change at once, whatever its device is doing; the answer comes when
    /// the file is written.
    pub fn change_settings(&self, uid: &str, change: SettingsChange) -> Ticket<Result<(), PatchError>> {
        let (reply, result) = ticket();
        if self.shared.quit.load(Ordering::SeqCst) {
            return result;
        }
        let stored = || self.shared.store(Snapshot::clone);
        self.shared.settings.change(uid, change, stored, reply);
        self.shared.notify();
        self.tell(Core::settings_changed);
        result
    }

    /// Resolves once every command sent before has run. A write waiting for
    /// an unlock has not.
    pub fn flushed(&self) -> Ticket<()> {
        self.call(|_, reply| reply.send(()))
    }

    /// Quits: a keyboard that does not answer is given up on, a write under
    /// way is finished, what waits for an unlock fails, and what is recorded
    /// and queued is written. Nothing runs afterwards.
    pub fn shutdown(&self) -> Ticket<()> {
        self.shared.quit.store(true, Ordering::SeqCst);
        self.call(|core, reply| {
            core.quit();
            core.quitting.push(reply);
        })
    }

    pub fn connect(&self, device: Device) -> OpenTicket {
        self.call(move |core, reply| core.connect(device, reply))
    }

    pub fn refresh_devices(&self) {
        self.tell(Core::refresh_devices);
    }

    pub fn set_device_list_active(&self, active: bool) {
        self.tell(move |core| core.set_device_list_active(active));
    }

    pub fn clear_error(&self) {
        self.tell(Core::clear_error);
    }

    /// Opens a `.pipette` file's text; see [`crate::snapshot::FileView`].
    pub fn open_file(&self, text: String, name: String, label: String) -> OpenTicket {
        self.call(move |core, reply| core.open_file(&text, &name, &label, reply))
    }

    pub fn open_dummy(&self, definition: String) -> OpenTicket {
        self.call(move |core, reply| core.open_dummy(&definition, reply))
    }

    pub fn set_sync_readiness(&self, readiness: SyncReadiness) {
        self.tell(move |core| core.set_sync_readiness(readiness));
    }

    /// A sync merge rewrote the local files of a unit.
    pub fn sync_unit_applied(&self, unit: String) {
        self.tell(move |core| core.sync_unit_applied(&unit));
    }

    pub fn set_reload_hold(&self, hold: ReloadHold, on: bool) {
        self.tell(move |core| core.set_reload_hold(hold, on));
    }
}

/// The commands on one keyboard or file, made by [`SessionHandle::on`].
pub struct KeyboardCommands<'a> {
    session: &'a SessionHandle,
    generation: u64,
    /// Set for the writes of a caller that may give up on them.
    stop: Option<Arc<AtomicBool>>,
}

impl KeyboardCommands<'_> {
    /// The same commands, whose writes are not made once `stop` is true: one
    /// still waiting for its turn, behind an unlock, is then answered
    /// [`EditError::Stopped`] when the turn comes. The unlock prompt stays:
    /// only the unlock or the keyboard ends a sequence.
    pub fn until(mut self, stop: Arc<AtomicBool>) -> Self {
        self.stop = Some(stop);
        self
    }

    /// `stale` is the answer when another connection is open.
    fn call<T: Send + 'static>(
        &self,
        stale: T,
        command: impl FnOnce(&mut Core, Reply<T>) + Send + 'static,
    ) -> Ticket<T> {
        let generation = self.generation;
        let stop = self.stop.clone();
        self.session.call(move |core, reply| {
            if core.generation() == generation {
                core.giving_up = stop;
                command(core, reply);
                core.giving_up = None;
            } else {
                reply.send(stale);
            }
        })
    }

    fn edit<T: Send + 'static>(
        &self,
        command: impl FnOnce(&mut Core, Reply<EditResult<T>>) + Send + 'static,
    ) -> Ticket<EditResult<T>> {
        self.call(Err(EditError::ConnectionChanged), command)
    }

    fn batch(
        &self,
        command: impl FnOnce(&mut Core, Reply<BatchResult>) + Send + 'static,
    ) -> Ticket<BatchResult> {
        self.call(BatchResult::failed(EditError::ConnectionChanged), command)
    }

    fn tell(&self, command: impl FnOnce(&mut Core) + Send + 'static) {
        let generation = self.generation;
        self.session.tell(move |core| {
            if core.generation() == generation {
                command(core);
            }
        });
    }

    /// Locks and closes. A keyboard that does not answer is given up on, and
    /// the writes still to come fail.
    pub fn disconnect(&self) -> Ticket<EditResult> {
        let shared = &self.session.shared;
        let announced = shared.generation.load(Ordering::SeqCst) == self.generation;
        if announced {
            shared.aborts.fetch_add(1, Ordering::SeqCst);
        }
        let generation = self.generation;
        self.session.call(move |core, reply| {
            if announced {
                core.abort_served();
            }
            if core.generation() == generation {
                core.disconnect(reply);
            } else {
                reply.send(Err(EditError::ConnectionChanged));
            }
        })
    }

    /// Reads another keyboard for the layout picker.
    pub fn probe(&self, device: Device) -> Ticket<EditResult<Box<ProbeResult>>> {
        self.edit(move |core, reply| core.probe(device, reply))
    }

    pub fn sideload_definition(&self, definition: String) -> OpenTicket {
        self.call(Err(ConnectionError::Cancelled), move |core, reply| {
            core.sideload_definition(&definition, reply);
        })
    }

    pub fn mark_file_saved(&self) {
        self.tell(Core::mark_file_saved);
    }

    /// One pick on a key or encoder, recorded for undo.
    pub fn set_keycode(
        &self,
        layer: u8,
        slot: Slot,
        keycode: u16,
        mask_part: Option<MaskPart>,
    ) -> Ticket<EditResult> {
        self.edit(move |core, reply| core.set_keycode(layer, slot, keycode, mask_part, reply))
    }

    /// Several keys at once; with `options.record` it is a paste.
    pub fn set_keys(
        &self,
        writes: Vec<KeyWrite>,
        options: SetKeysOptions,
    ) -> Ticket<Result<(), BulkWriteError>> {
        let stale = Err(BulkWriteError { applied: 0, cause: EditError::ConnectionChanged });
        self.call(stale, move |core, reply| core.set_keycodes(writes, options, reply))
    }

    /// Several encoder directions at once; none is recorded for undo, so a
    /// caller clears the history afterwards ([`Self::clear_history`]).
    /// `stop` ends the write before the next one once true.
    pub fn set_encoders(
        &self,
        writes: Vec<EncoderWrite>,
        stop: Option<Arc<AtomicBool>>,
    ) -> Ticket<Result<(), BulkWriteError>> {
        let stale = Err(BulkWriteError { applied: 0, cause: EditError::ConnectionChanged });
        self.call(stale, move |core, reply| core.set_encoders(writes, stop, reply))
    }

    /// Empties the undo and redo history, after the writes asked for before.
    pub fn clear_history(&self) -> Ticket<EditResult> {
        self.edit(Core::clear_history)
    }

    pub fn swap_keys(&self, layer: u8, from: Slot, to: Slot) -> Ticket<BatchResult> {
        self.batch(move |core, reply| core.swap_keys(layer, from, to, reply))
    }

    /// Undoes the top step; with `expected`, only when that entry is on top.
    /// A step whose places no longer hold what it left there is dropped with
    /// [`EditError::HistoryChanged`]; so for a redo.
    pub fn undo(&self, expected: Option<u64>) -> Ticket<BatchResult> {
        self.batch(move |core, reply| core.history_step(Direction::Undo, expected, reply))
    }

    pub fn redo(&self, expected: Option<u64>) -> Ticket<BatchResult> {
        self.batch(move |core, reply| core.history_step(Direction::Redo, expected, reply))
    }

    /// Applies a Key Label layout to the keymap. While one is on its way,
    /// another does nothing.
    pub fn rewrite_keymap(&self, table: KeymapRewriteTable) -> Ticket<BatchResult> {
        let Some(running) = RewriteRun::start(&self.session.shared.rewriting) else {
            let (reply, result) = ticket();
            reply.send(BatchResult::default());
            return result;
        };
        self.batch(move |core, reply| core.rewrite_keymap(table, running, reply))
    }

    pub fn set_layout_options(&self, options: u32) -> Ticket<EditResult> {
        self.edit(move |core, reply| core.set_layout_options(options, reply))
    }

    pub fn set_macros(&self, buffer: Vec<u8>, parsed: Option<Vec<Vec<MacroAction>>>) -> Ticket<EditResult> {
        self.edit(move |core, reply| core.set_macros(buffer, parsed, reply))
    }

    pub fn set_entry(&self, index: usize, entry: DynamicEntry) -> Ticket<EditResult> {
        self.edit(move |core, reply| core.set_entry(index, entry, reply))
    }

    /// Writes the entries as one command: nothing after one that fails is
    /// written.
    pub fn set_entries(&self, entries: Vec<(usize, DynamicEntry)>) -> Ticket<EntriesResult> {
        let changed = EntriesResult { written: Vec::new(), error: Some(EditError::ConnectionChanged) };
        self.call(changed, move |core, reply| core.set_entries(entries, reply))
    }

    pub fn set_layer_name(&self, layer: usize, name: String) -> Ticket<EditResult> {
        self.edit(move |core, reply| core.set_layer_name(layer, name, reply))
    }

    pub fn read_qmk_setting(&self, qsid: u16) -> Ticket<EditResult<Vec<u8>>> {
        self.edit(move |core, reply| core.read_qmk_setting(qsid, reply))
    }

    pub fn set_qmk_setting(&self, qsid: u16, data: Vec<u8>) -> Ticket<EditResult> {
        self.edit(move |core, reply| core.set_qmk_setting(qsid, data, reply))
    }

    /// Writes the bits `mask` takes of `data` over what the setting holds now.
    pub fn change_qmk_setting(&self, qsid: u16, data: Vec<u8>, mask: Vec<u8>) -> Ticket<EditResult<Vec<u8>>> {
        self.edit(move |core, reply| core.change_qmk_setting(qsid, data, mask, reply))
    }

    pub fn reset_qmk_settings(&self) -> Ticket<EditResult> {
        self.edit(Core::reset_qmk_settings)
    }

    pub fn set_lighting(&self, change: LightingChange) -> Ticket<EditResult> {
        self.edit(move |core, reply| core.set_lighting(change, reply))
    }

    pub fn save_lighting(&self) -> Ticket<EditResult> {
        self.edit(Core::save_lighting)
    }

    /// Applies a `.vil` or `.pipette` file (`read_layout_file`), or a saved
    /// copy (`LayoutFile::from`).
    pub fn apply_file(&self, file: LayoutFile) -> Ticket<Result<Applied, ApplyError>> {
        let stale = Err(ApplyError::NotStarted(EditError::ConnectionChanged));
        self.call(stale, move |core, reply| core.apply_file(file, reply))
    }

    /// What applying `file` would not bring over, to ask before applying.
    /// Writes nothing.
    pub fn preview_file(&self, file: LayoutFile) -> Ticket<Result<Applied, ApplyError>> {
        let stale = Err(ApplyError::NotStarted(EditError::ConnectionChanged));
        self.call(stale, move |core, reply| core.preview_file(&file, reply))
    }

    pub fn request_unlock(&self, macro_warning: bool) {
        self.tell(move |core| core.request_unlock(macro_warning));
    }

    /// Ends an unlock nobody waits for any more.
    pub fn cancel_unlock(&self) {
        self.tell(Core::cancel_unlock);
    }

    /// `stop_recording` confirms turning recording off, which a lock needs
    /// while it is on.
    pub fn lock(&self, stop_recording: bool) -> Ticket<EditResult> {
        self.edit(move |core, reply| core.lock(stop_recording, reply))
    }

    pub fn set_matrix_tester(&self, on: bool) {
        self.tell(move |core| core.set_matrix_tester(on));
    }

    pub fn set_typing_mode(&self, mode: Option<TypingMode>) {
        self.tell(move |core| core.set_typing_mode(mode));
    }

    /// The run of an open typing test view, which takes the matrix frames of
    /// [`TypingMode::Test`].
    pub fn set_typing_run(&self, run: Option<TypingRun>) {
        self.tell(move |core| core.set_typing_run(run));
    }

    /// The layer selected in a typing view.
    pub fn set_base_layer(&self, layer: u32) {
        self.tell(move |core| core.set_base_layer(layer));
    }
}

fn start(deps: SessionDeps) -> (SessionHandle, Core, Receiver<Msg>) {
    let (sender, receiver) = mpsc::channel::<Msg>();
    let queue = deps.queue.clone();
    let post = sender.clone();
    let written_unread = Arc::new(move |uid: &str| {
        let unit = sync_unit(uid);
        // The session may have quit already.
        drop(post.send(Box::new(move |core: &mut Core| core.sync_unit_applied(&unit))));
    });
    let shared = Arc::new(Shared::new(
        Arc::clone(&deps.files),
        Arc::clone(&deps.app),
        Arc::clone(&deps.clock),
        queue.clone(),
        written_unread,
    ));
    let clock = Arc::clone(&deps.clock);
    let core = Core::new(deps, sender.clone(), Arc::clone(&shared));
    let last = Arc::new(LastHandle { sender: sender.clone(), quit: Arc::clone(&shared.quit) });
    (SessionHandle { sender, shared, queue, clock, _last: last }, core, receiver)
}

/// Ends a session that has quit: the commands still to come are dropped
/// before the queued writes are waited for, so that a write which waits for
/// one of them is answered.
fn close(core: &mut Core, receiver: Receiver<Msg>, queue: &KeyQueue) {
    drop(receiver);
    queue.wait_idle();
    core.finish();
}

/// The owner run by its caller instead of a thread, for tests: nothing
/// happens until it is told to run.
pub struct Driver {
    core: Core,
    receiver: Option<Receiver<Msg>>,
    queue: KeyQueue,
}

impl Driver {
    pub fn new(deps: SessionDeps) -> (SessionHandle, Driver) {
        let (handle, core, receiver) = start(deps);
        let queue = handle.queue.clone();
        (handle, Driver { core, receiver: Some(receiver), queue })
    }

    /// Runs the commands sent and the timers due, until there is neither.
    pub fn run_pending(&mut self) {
        loop {
            while self.run_one() {}
            if !self.core.run_due() {
                break;
            }
        }
    }

    /// Runs one command, without the timers.
    pub fn run_one(&mut self) -> bool {
        let Some(message) = self.receiver.as_ref().and_then(|r| r.try_recv().ok()) else { return false };
        self.core.dispatch(message);
        if self.core.stopped
            && let Some(receiver) = self.receiver.take()
        {
            close(&mut self.core, receiver, &self.queue);
        }
        true
    }

    /// Moves the clock on by `ms`, running each timer at its time.
    pub fn advance(&mut self, clock: &ManualClock, ms: u64) {
        let end = clock.monotonic_ms() + ms;
        loop {
            self.run_pending();
            let now = clock.monotonic_ms();
            match self.core.next_deadline() {
                Some(at) if at <= end => clock.advance(at.saturating_sub(now)),
                _ => break,
            }
        }
        clock.advance(end.saturating_sub(clock.monotonic_ms()));
        self.run_pending();
    }
}

/// Starts the session on a thread of its own.
pub fn spawn(deps: SessionDeps) -> std::io::Result<SessionHandle> {
    let clock = Arc::clone(&deps.clock);
    let (handle, mut core, receiver) = start(deps);
    let queue = handle.queue.clone();
    thread::Builder::new().name("pipette-session".into()).spawn(move || {
        while !core.stopped {
            // A command is taken between two runs of the timers, however
            // long a slow keyboard makes those.
            core.run_due();
            let wait = core.next_deadline().map_or(Duration::from_secs(1), |at| {
                Duration::from_millis(at.saturating_sub(clock.monotonic_ms()))
            });
            match receiver.recv_timeout(wait) {
                Ok(message) => core.dispatch(message),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => core.quit(),
            }
        }
        close(&mut core, receiver, &queue);
    })?;
    Ok(handle)
}
