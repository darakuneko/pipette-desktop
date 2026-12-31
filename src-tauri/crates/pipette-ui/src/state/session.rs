// SPDX-License-Identifier: GPL-2.0-or-later
//! The session as an entity: the newest snapshot on the main thread. The
//! session publishes from its own thread as often as it changes; the entity
//! takes the newest one and then waits a frame, so it changes at most once
//! per frame.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{AppContext as _, Context, Entity, Task};
use pipette_session::{KeyboardCommands, SessionHandle, Snapshot};
use tokio::sync::watch;

/// One frame at 60 Hz.
pub const FRAME: Duration = Duration::from_millis(16);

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
        self.snapshot = snapshot;
        self.updates += 1;
        cx.notify();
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

impl Drop for SessionModel {
    fn drop(&mut self) {
        self.handle.unsubscribe(self.subscriber);
    }
}
