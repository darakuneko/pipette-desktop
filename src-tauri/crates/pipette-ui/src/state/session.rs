// SPDX-License-Identifier: GPL-2.0-or-later
//! The session as an entity: the newest snapshot on the main thread. The
//! session publishes from its own thread as often as it changes; the entity
//! takes the newest one and then waits a frame, so it changes at most once
//! per frame.
//!
//! Its observers draw what they see of it, so it does not notify them when
//! nothing but the counts of a recording has changed, which change with every
//! key typed: it emits [`Counted`] then, for those that want the counts.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{AppContext as _, Context, Entity, EventEmitter, Task};
use pipette_session::{KeyboardCommands, SessionHandle, Snapshot};
use tokio::sync::watch;

/// One frame at 60 Hz.
pub const FRAME: Duration = Duration::from_millis(16);

/// Only the counts of the recording have changed (the keystrokes and the rate
/// of [`pipette_session::RecordingView`]).
pub struct Counted;

/// Whether `new` differs from `old` in the counts of the recording and in
/// nothing a view shows.
fn only_counted(old: &Snapshot, new: &Snapshot) -> bool {
    // Every field is named, so that a new one has to be decided here.
    let Snapshot {
        revision: _,
        generation,
        devices,
        connection,
        not_responding,
        error,
        syncing,
        reading,
        keyboard,
        settings,
        unlock,
        matrix,
        history,
        recording,
        restore_seq,
        activity,
        file,
    } = new;
    fn same<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
        a.as_ref().map(Arc::as_ptr) == b.as_ref().map(Arc::as_ptr)
    }
    let counted = (recording.keystrokes, recording.keystrokes_per_minute)
        != (old.recording.keystrokes, old.recording.keystrokes_per_minute);
    counted
        && recording.recording == old.recording.recording
        && recording.active_layer == old.recording.active_layer
        && *generation == old.generation
        && Arc::ptr_eq(devices, &old.devices)
        && *connection == old.connection
        && *not_responding == old.not_responding
        && *error == old.error
        && *syncing == old.syncing
        && *reading == old.reading
        && same(keyboard, &old.keyboard)
        && same(settings, &old.settings)
        && same(unlock, &old.unlock)
        && *matrix == old.matrix
        && *history == old.history
        && *restore_seq == old.restore_seq
        && *activity == old.activity
        && *file == old.file
}

pub struct SessionModel {
    handle: SessionHandle,
    snapshot: Arc<Snapshot>,
    updates: u64,
    subscriber: u64,
    _bridge: Task<()>,
}

impl SessionModel {
    pub fn new(handle: SessionHandle, cx: &mut gpui_kit::App) -> Entity<Self> {
        cx.new(|cx| Self::subscribed(handle, cx))
    }

    fn subscribed(handle: SessionHandle, cx: &mut Context<Self>) -> Self {
        let (sender, mut receiver) = watch::channel(handle.snapshot());
        let subscriber = handle.subscribe(move |snapshot| {
            // Only an app that is ending has dropped the receiver.
            let _ = sender.send(snapshot);
        });
        let snapshot = handle.snapshot();
        let bridge = cx.spawn(async move |this, cx| {
            // The session may already hold a keyboard, restored before this
            // subscribed: the observers made after this entity take it from
            // this notification.
            let _ = this.update(cx, |_, cx| cx.notify());
            while receiver.changed().await.is_ok() {
                let newest = receiver.borrow_and_update().clone();
                if this.update(cx, |this, cx| this.apply(newest, cx)).is_err() {
                    break;
                }
                cx.background_executor().timer(FRAME).await;
            }
        });
        Self { handle, snapshot, updates: 0, subscriber, _bridge: bridge }
    }

    fn apply(&mut self, snapshot: Arc<Snapshot>, cx: &mut Context<Self>) {
        if snapshot.revision <= self.snapshot.revision {
            return;
        }
        let counted = only_counted(&self.snapshot, &snapshot);
        self.snapshot = snapshot;
        self.updates += 1;
        if counted {
            cx.emit(Counted);
        } else {
            cx.notify();
        }
    }

    /// Takes the newest snapshot without waiting for the frame, after a
    /// command's answer: the entity then shows what the answer is about.
    pub(super) fn catch_up(&mut self, cx: &mut Context<Self>) {
        self.apply(self.handle.snapshot(), cx);
    }

    pub fn handle(&self) -> &SessionHandle {
        &self.handle
    }

    pub fn snapshot(&self) -> &Arc<Snapshot> {
        &self.snapshot
    }

    /// How many snapshots have become updates of this entity.
    pub fn updates(&self) -> u64 {
        self.updates
    }

    /// The commands on the keyboard or file that is shown.
    pub fn commands(&self) -> KeyboardCommands<'_> {
        self.handle.on(&self.snapshot)
    }
}

impl EventEmitter<Counted> for SessionModel {}

impl Drop for SessionModel {
    fn drop(&mut self) {
        self.handle.unsubscribe(self.subscriber);
    }
}
