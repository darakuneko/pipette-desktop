// SPDX-License-Identifier: GPL-2.0-or-later
//! The one owner of the device and of the session state. Commands arrive as
//! messages and run one at a time, timers run between them, and a write that
//! waits for an unlock is parked rather than waited for.

mod connection;
mod edit;
mod keymap;
mod lighting;
pub(crate) mod link;
mod matrix;
mod open;
mod reload;
mod settings;
mod sync;
mod unlock;
mod vil;

pub(crate) use settings::sync_unit;
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::time::Duration;

use pipette_js_json::{Object, Value};
use pipette_vial::{LoadPhase, Protocol};

use crate::auto_lock::AutoLock;
use crate::clock::Clock;
use crate::history::{Direction, History};
use crate::keyboard::{Keyboard, Mode};
use crate::ports::{AppSettings, CloudSync, Device, DevicePort, KeyboardFiles, TypingRecorder};
use crate::recording::Recording;
use crate::restore::{LastDevice, SessionRestore};
use crate::settings::{KeyQueue, KeyboardSettings, ReloadHold};
use crate::shared::Shared;
use crate::snapshot::{Connection, ConnectionError, FileView, HistoryView, RecordingView, Snapshot};
use crate::ticket::Reply;

pub use edit::{BatchResult, BulkWriteError, DynamicEntry, EditError, EditResult, EntriesResult};
pub use keymap::{EncoderWrite, KeyWrite, RewriteRun, SetKeysOptions};
pub use lighting::LightingChange;
pub use matrix::MATRIX_POLL_INTERVAL_MS;
pub use sync::SyncReadiness;
pub use vil::{Applied, ApplyError};

use link::{Link, Policy};
use matrix::MatrixState;
use sync::SyncState;
use unlock::UnlockState;

/// The interval of the device list poll and the connection check. An open
/// keyboard that was sent nothing for this long is asked for its status, so
/// that a dead handle is noticed.
pub const DEVICE_POLL_INTERVAL_MS: u64 = 1000;

/// Requests refused in a row after which a connect under way is given up.
pub const MAX_FAILED_REQUESTS: u32 = 5;

/// Requests refused in a row after which the open keyboard's path is opened
/// again.
const REOPEN_AFTER: u32 = 2;

/// How long to wait after the `tries`th request in a row without an answer:
/// longer each time, up to eight polls.
fn quiet_wait(tries: u32) -> u64 {
    DEVICE_POLL_INTERVAL_MS << tries.saturating_sub(1).min(3)
}

/// Everything the session reaches outside itself with.
pub struct SessionDeps {
    pub clock: Arc<dyn Clock>,
    pub device: Arc<dyn DevicePort>,
    pub files: Arc<dyn KeyboardFiles>,
    pub app: Arc<dyn AppSettings>,
    pub cloud: Arc<dyn CloudSync>,
    pub recorder: Arc<dyn TypingRecorder>,
    /// The delay between the attempts of a command the keyboard echoed.
    pub sleep: Arc<dyn Fn(Duration) + Send + Sync>,
    /// Shared with whatever else writes a keyboard's files (snapshots).
    pub queue: KeyQueue,
}

pub(crate) type Msg = Box<dyn FnOnce(&mut Core) + Send>;

enum Conn {
    Idle,
    Connecting {
        device: Device,
        stage: crate::snapshot::ConnectStage,
        reply: Reply<Result<(), ConnectionError>>,
    },
    Open {
        device: Device,
        mode: Mode,
    },
}

struct OpenFile {
    label: String,
    saved_activity: u64,
    /// What a QMK settings reset goes back to.
    qmk_baseline: Object,
}

pub(crate) struct Core {
    deps: SessionDeps,
    post: Sender<Msg>,
    shared: Arc<Shared>,
    /// For the user's writes, which wait for a keyboard that is slow.
    protocol: Arc<Protocol<Link>>,
    /// For polls and the lock on the way out, which are sent once.
    once: Arc<Protocol<Link>>,

    devices: Arc<Vec<Device>>,
    device_list_active: bool,
    device_list_read: bool,
    next_device_poll: u64,
    /// When the devices were last polled.
    last_device_poll: u64,
    conn: Conn,
    /// Which connection this is; a command made for another is refused.
    generation: u64,
    /// The open keyboard is being disconnected.
    disconnecting: bool,
    error: Option<ConnectionError>,
    /// The open keyboard's handle is closed until its path can be opened
    /// again, and how often that was tried and when it is next.
    handle_closed: bool,
    /// The path was opened again in an unlock sequence: what is held has yet
    /// to be compared with the keyboard there, before anything is written.
    reopened: bool,
    /// The part of the open keyboard being read anew.
    reading: Option<LoadPhase>,
    /// When a reading that failed is tried again, and how often it failed.
    reload_at: u64,
    reload_tries: u32,
    reopen_tries: u32,
    reopen_at: u64,
    /// When a keyboard that says nothing is next asked for its status.
    ask_again_at: u64,
    restore: SessionRestore,

    keyboard: Option<Arc<Keyboard>>,
    file: Option<OpenFile>,
    holds: HashSet<ReloadHold>,
    /// A reload left a held field different from the file.
    reload_after_hold: bool,

    unlock: UnlockState,
    /// Set while the command being run is one its caller may give up on, for
    /// the writes it queues.
    pub(crate) giving_up: Option<Arc<AtomicBool>>,
    auto_lock: AutoLock,
    matrix: MatrixState,
    /// The window is off the screen, so nothing sees the typing view.
    window_hidden: bool,
    recording: Recording,
    history: History,
    sync: SyncState,

    activity: u64,
    restore_seq: u64,
    dirty: bool,
    pub(crate) stopped: bool,
    /// Who asked to quit, answered once the queued writes are done.
    pub(crate) quitting: Vec<Reply<()>>,
}

/// A protocol over the open keyboard with `policy`.
fn protocol_of(deps: &SessionDeps, shared: &Arc<Shared>, policy: Policy) -> Protocol<Link> {
    let link = Link::new(Arc::clone(&deps.device), Arc::clone(shared), Arc::clone(&deps.clock), policy);
    let sleep = Arc::clone(&deps.sleep);
    Protocol::with_sleeper(link, move |d: Duration| sleep(d))
}

impl Core {
    pub(crate) fn new(deps: SessionDeps, post: Sender<Msg>, shared: Arc<Shared>) -> Self {
        let now = deps.clock.monotonic_ms();
        let protocol = Arc::new(protocol_of(&deps, &shared, Policy::Edit));
        let once = Arc::new(protocol_of(&deps, &shared, Policy::Once));
        let enabled = deps.app.get("restoreLastSession") == Some(Value::Bool(true));
        let last = deps.app.get("lastDevice").as_ref().and_then(LastDevice::from_value);
        let max_history = max_history(deps.app.as_ref());
        Self {
            protocol,
            once,
            post,
            shared,
            devices: Arc::default(),
            device_list_active: false,
            device_list_read: false,
            next_device_poll: now,
            last_device_poll: now,
            conn: Conn::Idle,
            generation: 0,
            disconnecting: false,
            error: None,
            handle_closed: false,
            reopened: false,
            reading: None,
            reload_at: 0,
            reload_tries: 0,
            reopen_tries: 0,
            reopen_at: 0,
            ask_again_at: 0,
            restore: SessionRestore::new(enabled, last, now),
            keyboard: None,
            file: None,
            holds: HashSet::new(),
            reload_after_hold: false,
            unlock: UnlockState::default(),
            giving_up: None,
            auto_lock: AutoLock::default(),
            matrix: MatrixState::default(),
            window_hidden: false,
            recording: Recording::new(),
            history: History::new(max_history),
            sync: SyncState::default(),
            activity: 0,
            restore_seq: 0,
            dirty: true,
            stopped: false,
            quitting: Vec::new(),
            deps,
        }
    }

    fn mono(&self) -> u64 {
        self.deps.clock.monotonic_ms()
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// A disconnect a handle has announced is now being carried out.
    pub(crate) fn abort_served(&self) {
        self.shared.served.fetch_add(1, Ordering::SeqCst);
    }

    /// What follows belongs to a new connection.
    fn begin_connection(&mut self) {
        self.generation += 1;
        self.shared.generation.store(self.generation, Ordering::SeqCst);
        self.dirty = true;
    }

    /// Runs `work`. A panic in it drops the answers it holds, which closes
    /// their tickets. The state may then be half changed, so the connection is
    /// dropped and everything that waits is answered; the session goes on, or
    /// finishes its quit. Returns whether `work` ran through.
    fn guard(&mut self, work: impl FnOnce(&mut Core)) -> bool {
        let done = catch_unwind(AssertUnwindSafe(|| work(self))).is_ok();
        if !done {
            log::error!("The session panicked and drops the connection");
            self.unlock.recover();
            self.disconnecting = false;
            let connecting = matches!(self.conn, Conn::Connecting { .. });
            let reason =
                if connecting { ConnectionError::DeviceLoadFailed } else { ConnectionError::Cancelled };
            self.teardown(reason);
            self.error = connecting.then_some(reason);
            self.dirty = true;
        }
        done
    }

    /// One step of closing a connection, guarded on its own: a panic in it
    /// leaves the other steps to be done.
    pub(crate) fn step(&mut self, work: impl FnOnce(&mut Core)) -> bool {
        let done = catch_unwind(AssertUnwindSafe(|| work(self))).is_ok();
        if !done {
            log::error!("A step of closing the connection panicked");
        }
        done
    }

    /// Brings the state up to date after work, and publishes it.
    fn settle(&mut self) {
        if !self.guard(Core::after_change) {
            self.guard(Core::publish);
        }
        self.shared.outbox.flush();
    }

    pub(crate) fn dispatch(&mut self, msg: Msg) {
        self.guard(msg);
        self.settle();
    }

    /// The next time a timer is due.
    pub(crate) fn next_deadline(&mut self) -> Option<u64> {
        if self.stopped {
            return None;
        }
        // The recorder's deadline is on the wall clock the events carry, the
        // test's on the monotonic one: both are taken as a wait from now.
        let tap_hold = self.tap_hold_wait().map(|wait| self.mono() + wait);
        [
            Some(self.next_device_poll),
            self.unlock.next_poll(),
            self.matrix.next_poll(),
            self.auto_lock.deadline_ms(),
            self.next_download_retry(),
            tap_hold,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Runs the timers that are due. Returns whether any was.
    pub(crate) fn run_due(&mut self) -> bool {
        if self.stopped {
            return false;
        }
        let mut ran = false;
        if self.tap_hold_wait() == Some(0) {
            self.guard(Core::expire_tap_holds);
            ran = true;
        }
        if self.unlock.next_poll().is_some_and(|at| at <= self.mono()) {
            self.guard(Core::poll_unlock);
            ran = true;
        }
        if self.next_device_poll <= self.mono() {
            self.next_device_poll = self.mono() + DEVICE_POLL_INTERVAL_MS;
            self.guard(Core::device_tick);
            ran = true;
        }
        if self.matrix.next_poll().is_some_and(|at| at <= self.mono()) {
            self.guard(Core::poll_matrix);
            ran = true;
        }
        if self.next_download_retry().is_some_and(|at| at <= self.mono()) {
            self.guard(Core::download_retry_due);
            ran = true;
        }
        if self.auto_lock.fire(self.mono()) {
            self.guard(Core::auto_lock_now);
            ran = true;
        }
        if ran {
            self.settle();
        }
        ran
    }

    /// Brings everything that follows from the state up to date, then
    /// publishes it.
    fn after_change(&mut self) {
        if !self.stopped {
            self.show_layer_names();
            self.sync_matrix_with_lock();
            self.sync_recording();
            self.check_record_gate();
            self.sync_auto_lock();
            self.sync_auto_download();
            self.schedule_matrix_poll();
        }
        self.publish();
    }

    /// Publishes the state if it changed, then hands out the answers.
    fn publish(&mut self) {
        self.publish_snapshot();
        self.shared.outbox.flush();
    }

    fn publish_snapshot(&mut self) {
        let now = self.deps.clock.now_ms();
        let recording = RecordingView {
            recording: self.recording.target().is_some(),
            keystrokes: self.recording.counter.count(),
            keystrokes_per_minute: self.recording.counter.kpm(now),
            active_layer: self.active_layer(),
        };
        if !self.dirty && self.shared.latest().recording == recording {
            return;
        }
        self.dirty = false;
        let connection = match &self.conn {
            Conn::Connecting { device, .. } | Conn::Open { device, .. } if self.disconnecting => {
                Connection::Disconnecting { device: device.clone() }
            }
            Conn::Idle => Connection::Disconnected,
            Conn::Connecting { device, stage, .. } => {
                Connection::Connecting { device: device.clone(), stage: *stage }
            }
            Conn::Open { device, mode } => Connection::Connected { device: device.clone(), mode: *mode },
        };
        let file = self
            .file
            .as_ref()
            .map(|f| FileView { label: f.label.clone(), unsaved: f.saved_activity != self.activity });
        let snapshot = Snapshot {
            // The revision, the settings and the retry state are the shared
            // state's to fill in.
            revision: 0,
            settings: None,
            not_responding: false,
            generation: self.generation,
            devices: Arc::clone(&self.devices),
            connection,
            error: self.error,
            syncing: self.sync.background_running(),
            reading: self.reading,
            keyboard: self.keyboard.clone(),
            unlock: self.unlock.view(),
            matrix: self.matrix.view(),
            history: HistoryView {
                undo: self.history.top(Direction::Undo).cloned(),
                redo: self.history.top(Direction::Redo).cloned(),
            },
            recording,
            restore_seq: self.restore_seq,
            activity: self.activity,
            file,
        };
        self.shared.store(|_| snapshot);
        self.shared.notify();
    }

    fn mode(&self) -> Option<Mode> {
        match self.conn {
            Conn::Open { mode, .. } => Some(mode),
            _ => None,
        }
    }

    /// A connected keyboard is open.
    fn live(&self) -> bool {
        self.mode() == Some(Mode::Device)
    }

    fn settings(&self) -> Option<Arc<KeyboardSettings>> {
        self.shared.settings.current()
    }

    fn keyboard_mut(&mut self) -> Option<&mut Keyboard> {
        self.dirty = true;
        self.keyboard.as_mut().map(Arc::make_mut)
    }

    /// Ends the session: nothing more runs afterwards. What waits for an
    /// unlock is answered and what is recorded is handed over; the keyboard
    /// is left as it is. The caller then drops the commands still to come and
    /// waits for the queued writes.
    pub(crate) fn quit(&mut self) {
        if self.stopped {
            return;
        }
        // Set first: nothing below may leave the session running.
        self.stopped = true;
        self.teardown(ConnectionError::Cancelled);
        self.dirty = true;
    }

    /// The last step of a quit, once nothing is queued.
    pub(crate) fn finish(&mut self) {
        for reply in self.quitting.drain(..) {
            reply.send(());
        }
        self.shared.outbox.flush();
    }
}

fn max_history(app: &dyn AppSettings) -> usize {
    match app.get("maxKeymapHistory") {
        Some(Value::Number(n)) if n >= 0.0 => n as usize,
        _ => 100,
    }
}
