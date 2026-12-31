// SPDX-License-Identifier: GPL-2.0-or-later
//! What the handles and the owner both reach: the latest snapshot and its
//! subscribers, the flags a handle raises while the owner waits for the
//! device, and the settings of the open keyboard, which a patch changes
//! without waiting for anything.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::clock::Clock;
use crate::ports::{AppSettings, KeyboardFiles};
use crate::settings::{KeyQueue, SettingsBook, WrittenUnread};
use crate::snapshot::{MatrixSample, Snapshot};
use crate::ticket::Outbox;

type Subscriber = Arc<dyn Fn(Arc<Snapshot>) + Send + Sync>;
type MatrixSubscriber = Arc<dyn Fn(&MatrixSample) + Send + Sync>;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs a callback of the caller's. Its panic must not take the session down.
pub(crate) fn guarded(call: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(call)).is_err() {
        log::error!("A subscriber of the session panicked");
    }
}

pub(crate) struct Shared {
    latest: Mutex<Arc<Snapshot>>,
    revision: AtomicU64,
    /// Held by the one thread calling the subscribers.
    delivering: Mutex<()>,
    delivered: AtomicU64,
    subscribers: Mutex<Vec<(u64, Subscriber)>>,
    matrix_subscribers: Mutex<Vec<(u64, MatrixSubscriber)>>,
    next_subscriber: AtomicU64,
    pub(crate) outbox: Outbox,
    /// The connection the owner is on.
    pub(crate) generation: AtomicU64,
    /// Disconnects asked for, and those the owner has carried out.
    pub(crate) aborts: AtomicU64,
    pub(crate) served: AtomicU64,
    /// Set by a quit, for good.
    pub(crate) quit: Arc<AtomicBool>,
    /// A request failed while giving up: nothing more waits for the device.
    pub(crate) cut: AtomicBool,
    /// Requests in a row the keyboard did not answer in time.
    pub(crate) silent: AtomicU32,
    /// Requests in a row the handle refused at once, as one does that a replug
    /// or a suspend has left behind.
    pub(crate) broken: AtomicU32,
    /// How many requests went unanswered, ever.
    pub(crate) silences: AtomicU32,
    /// A request of the user's writes went unanswered: the keyboard may still
    /// make it later, so what is held has to be read again.
    pub(crate) unconfirmed: AtomicBool,
    /// When the device last answered, on the monotonic clock.
    pub(crate) last_answer: AtomicU64,
    not_responding: AtomicBool,
    pub(crate) rewriting: Arc<AtomicBool>,
    pub(crate) settings: SettingsBook,
}

impl Shared {
    pub(crate) fn new(
        files: Arc<dyn KeyboardFiles>,
        app: Arc<dyn AppSettings>,
        clock: Arc<dyn Clock>,
        queue: KeyQueue,
        written_unread: WrittenUnread,
    ) -> Self {
        Self {
            latest: Mutex::default(),
            revision: AtomicU64::new(0),
            delivering: Mutex::default(),
            delivered: AtomicU64::new(0),
            subscribers: Mutex::default(),
            matrix_subscribers: Mutex::default(),
            next_subscriber: AtomicU64::new(0),
            outbox: Outbox::default(),
            generation: AtomicU64::new(0),
            aborts: AtomicU64::new(0),
            served: AtomicU64::new(0),
            quit: Arc::default(),
            cut: AtomicBool::new(false),
            silent: AtomicU32::new(0),
            broken: AtomicU32::new(0),
            silences: AtomicU32::new(0),
            unconfirmed: AtomicBool::new(false),
            last_answer: AtomicU64::new(0),
            not_responding: AtomicBool::new(false),
            rewriting: Arc::default(),
            settings: SettingsBook::new(files, app, clock, queue, written_unread),
        }
    }

    /// A disconnect or a quit has been asked for and not carried out yet:
    /// nothing should wait for the device.
    pub(crate) fn aborting(&self) -> bool {
        self.quit.load(Ordering::SeqCst)
            || self.aborts.load(Ordering::SeqCst) > self.served.load(Ordering::SeqCst)
    }

    pub(crate) fn latest(&self) -> Arc<Snapshot> {
        Arc::clone(&lock(&self.latest))
    }

    /// Stores `make`'s snapshot with the settings of this moment and the next
    /// revision. The caller then calls [`Self::notify`].
    pub(crate) fn store(&self, make: impl FnOnce(&Snapshot) -> Snapshot) {
        let mut latest = lock(&self.latest);
        let mut snapshot = make(&latest);
        snapshot.settings = self.settings.current();
        snapshot.not_responding = self.not_responding.load(Ordering::SeqCst);
        snapshot.revision = self.revision.fetch_add(1, Ordering::SeqCst) + 1;
        *latest = Arc::new(snapshot);
    }

    /// Hands the latest snapshot to the subscribers, one caller at a time and
    /// never an older one after a newer. A call made while another delivers,
    /// from a subscriber too, is taken over by that one.
    pub(crate) fn notify(&self) {
        loop {
            {
                let Ok(_delivering) = self.delivering.try_lock() else { return };
                let snapshot = self.latest();
                if self.delivered.swap(snapshot.revision, Ordering::SeqCst) != snapshot.revision {
                    let subscribers: Vec<_> =
                        lock(&self.subscribers).iter().map(|(_, s)| Arc::clone(s)).collect();
                    for subscriber in subscribers {
                        guarded(|| subscriber(Arc::clone(&snapshot)));
                    }
                }
            }
            if self.delivered.load(Ordering::SeqCst) == self.latest().revision {
                return;
            }
        }
    }

    /// Publishes the latest snapshot again with what a handle or a request
    /// changed outside the owner's own publishing.
    pub(crate) fn republish(&self) {
        self.store(Snapshot::clone);
        self.notify();
    }

    pub(crate) fn set_not_responding(&self, on: bool) {
        if self.not_responding.swap(on, Ordering::SeqCst) != on {
            self.republish();
        }
    }

    pub(crate) fn subscribe(&self, subscriber: Subscriber) -> u64 {
        let id = self.next_subscriber.fetch_add(1, Ordering::SeqCst);
        lock(&self.subscribers).push((id, subscriber));
        id
    }

    pub(crate) fn subscribe_matrix(&self, subscriber: MatrixSubscriber) -> u64 {
        let id = self.next_subscriber.fetch_add(1, Ordering::SeqCst);
        lock(&self.matrix_subscribers).push((id, subscriber));
        id
    }

    pub(crate) fn unsubscribe(&self, id: u64) {
        lock(&self.subscribers).retain(|(other, _)| *other != id);
        lock(&self.matrix_subscribers).retain(|(other, _)| *other != id);
    }

    pub(crate) fn matrix_frame(&self, sample: &MatrixSample) {
        let subscribers: Vec<_> = lock(&self.matrix_subscribers).iter().map(|(_, s)| Arc::clone(s)).collect();
        for subscriber in subscribers {
            guarded(|| subscriber(sample));
        }
    }
}
