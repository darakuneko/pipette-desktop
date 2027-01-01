// SPDX-License-Identifier: GPL-2.0-or-later
//! What the screen is given from outside, and the keeping of what a run
//! leaves behind.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use pipette_session::{Clock, SessionHandle, TypingRecorder};
use pipette_typing_test::entropy::Entropy;
use pipette_typing_test::host::{Event, Outcome, TypingTestHost};
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::run_state::Now;
use pipette_typing_test::typing_test::Load;

use super::services::TypingServices;
use super::settings::TypingSettings;

/// The storage of what a run leaves: the keyboard's results, run logs and
/// paused test. The screen calls it as the host says so, on the thread of the
/// view or of the session, so that nothing waits for a window that may close.
/// A call should only hand its work on.
pub trait TypingStore: Send + Sync {
    /// Adds a result to the keyboard's history.
    fn save_result(&self, uid: &str, result: &TypingTestResult);

    /// Renames the saved result of `date`; an empty name clears it.
    fn rename_result(&self, uid: &str, date: &str, name: &str);

    /// Removes the saved result of `date`.
    fn delete_result(&self, uid: &str, date: &str);

    fn save_run_log(&self, uid: &str, log: &RunKeystrokeLog);

    /// Keeps the paused test of the keyboard, replacing an earlier one.
    fn save_memory(&self, uid: &str, memory: &TypingTestMemory);

    /// Removes the paused test: its run ended.
    fn clear_memory(&self, uid: &str);
}

/// The services the screen runs on.
pub struct TypingPorts {
    pub store: Arc<dyn TypingStore>,
    /// Writes the keyboard's settings; the session's handle does.
    pub settings: Arc<dyn TypingSettings>,
    /// The word lists, texts and results.
    pub services: Arc<dyn TypingServices>,
    /// Takes the analytics events in the order the session records its own.
    pub recorder: Arc<dyn TypingRecorder>,
    pub clock: Arc<dyn Clock>,
    pub entropy: Box<dyn Entropy + Send>,
    /// Where the matrix poll's frames come from; `None` without a keyboard.
    pub session: Option<SessionHandle>,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The host, locked. Every lock is held only for one call.
pub(super) type SharedHost = Arc<Mutex<TypingTestHost>>;

/// The moment on both of the clock's times.
pub(super) fn now(clock: &dyn Clock) -> Now {
    Now { monotonic_ms: clock.monotonic_ms() as f64, wall_ms: clock.now_ms() as f64 }
}

/// What of an outcome the view follows.
pub(super) struct Followed {
    pub load: Load,
    /// A result added to the history.
    pub saved: Option<TypingTestResult>,
    /// A saved result's date and new name.
    pub renamed: Option<(String, String)>,
}

impl Followed {
    pub(super) fn of(outcome: Outcome) -> Self {
        Self { load: outcome.load, saved: outcome.save_result, renamed: outcome.rename }
    }
}

/// Keeps what the outcomes of one keyboard's host ask to keep.
pub(super) struct Keeper {
    /// The keyboard the screen is of: results are kept under it, also when it
    /// has been unplugged by the time they come.
    pub uid: String,
    pub store: Arc<dyn TypingStore>,
    pub recorder: Arc<dyn TypingRecorder>,
}

impl Keeper {
    /// Gives the host an event of the view and keeps what comes of it. The
    /// events reach the recorder before the host is let go, so that they
    /// stay in order with those of the matrix.
    pub fn run(&self, host: &Mutex<TypingTestHost>, event: Event<'_>, now: Now) -> Followed {
        let outcome = {
            let mut host = lock(host);
            let mut outcome = host.handle(event, now);
            for event in std::mem::take(&mut outcome.events) {
                self.recorder.event(event);
            }
            if let Some(uid) = outcome.flush_uid.take() {
                self.recorder.flush(&uid);
            }
            outcome
        };
        self.keep(&outcome);
        Followed::of(outcome)
    }

    /// The saves of an outcome. The session's own calls have sent the events
    /// already.
    pub fn keep(&self, outcome: &Outcome) {
        if let Some(result) = &outcome.save_result {
            self.store.save_result(&self.uid, result);
        }
        if let Some((date, name)) = &outcome.rename {
            self.store.rename_result(&self.uid, date, name);
        }
        if let Some((uid, log)) = &outcome.save_log {
            self.store.save_run_log(uid, log);
        }
        if let Some(memory) = &outcome.save_memory {
            self.store.save_memory(&self.uid, memory);
        }
        if outcome.clear_memory {
            self.store.clear_memory(&self.uid);
        }
    }
}
