// SPDX-License-Identifier: GPL-2.0-or-later
//! The cloud downloads around a connection (`useDeviceAutoSync.ts` and the
//! waits of `useDeviceLifecycle.ts`). A download runs elsewhere and reports
//! back as a message, so the owner keeps working meanwhile.

use pipette_js_json::Value;

use super::{Core, Msg};
use crate::keyboard::Mode;
use crate::ports::{DownloadScope, SyncDone, SyncOutcome};
use crate::snapshot::ConnectStage;

const PACKS_PULLED_KEY: &str = "packsPulledOnce";
const EMPTY_UID: &str = "0x0";
/// The wait after a keyboard's download that did not complete, doubled after
/// each further one, and the longest it grows to.
const RETRY_FIRST_MS: u64 = 5_000;
const RETRY_LONGEST_MS: u64 = 300_000;
/// How often a download that stays partial is asked for.
const PARTIAL_TRIES: u32 = 3;

/// Whether cloud sync can run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncReadiness {
    /// The sync state is still being read.
    pub loading: bool,
    pub auto_sync: bool,
    pub authenticated: bool,
    pub has_password: bool,
}

impl SyncReadiness {
    pub fn ready(self) -> bool {
        !self.loading && self.auto_sync && self.authenticated && self.has_password
    }
}

/// What a connect is waiting for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Keyboard,
    Packs,
}

#[derive(Default)]
pub(crate) struct SyncState {
    ready: bool,
    /// The keyboard whose files were asked for since it was opened; none once
    /// that download did not complete.
    requested_uid: Option<String>,
    /// When they are asked for again, and how often they did not complete.
    retry_at: Option<u64>,
    failed: u32,
    /// How often they came only in part.
    partial: u32,
    connect: Option<(u64, Step)>,
    background: Option<u64>,
    last_id: u64,
}

impl SyncState {
    pub(crate) fn waiting_to_connect(&self) -> bool {
        self.connect.is_some()
    }

    pub(crate) fn background_running(&self) -> bool {
        self.background.is_some()
    }

    /// A download still running is no longer waited for.
    pub(crate) fn forget_keyboard(&mut self) {
        self.requested_uid = None;
        self.retry_at = None;
        self.failed = 0;
        self.partial = 0;
        self.connect = None;
        self.background = None;
    }
}

/// Reports a pass that was dropped without an outcome as failed.
struct Done(Option<Box<dyn FnOnce(SyncOutcome) + Send>>);

impl Done {
    fn finish(&mut self, outcome: SyncOutcome) {
        if let Some(done) = self.0.take() {
            done(outcome);
        }
    }
}

impl Drop for Done {
    fn drop(&mut self) {
        self.finish(SyncOutcome::Failed);
    }
}

impl Core {
    pub(crate) fn set_sync_readiness(&mut self, readiness: SyncReadiness) {
        self.sync.ready = readiness.ready();
    }

    fn start_download(&mut self, scope: DownloadScope) -> u64 {
        self.sync.last_id += 1;
        let id = self.sync.last_id;
        let post = self.post.clone();
        let mut done = Done(Some(Box::new(move |outcome| {
            let message: Msg = Box::new(move |core: &mut Core| core.download_done(id, outcome));
            // The session has ended.
            drop(post.send(message));
        })));
        let done: SyncDone = Box::new(move |outcome| done.finish(outcome));
        self.deps.cloud.download(scope, done);
        id
    }

    /// The keyboard has identified itself while connecting.
    pub(crate) fn start_connect_download(&mut self, uid: &str) {
        if !self.sync.ready || uid == EMPTY_UID || uid.is_empty() {
            return;
        }
        self.sync.requested_uid = Some(uid.to_owned());
        // One pass covers the favorites and the keyboard, as two would find
        // each other running.
        let id = self.start_download(DownloadScope::FavoritesAndKeyboard(uid.to_owned()));
        self.sync.connect = Some((id, Step::Keyboard));
    }

    /// Until the keyboard's files have been downloaded whole, what is changed
    /// is made on top of old files, so they are asked for again. A file that
    /// cannot be taken keeps a pass partial for good: after a few the polling
    /// sees to the rest.
    fn keyboard_download_ended(&mut self, outcome: SyncOutcome) {
        if outcome == SyncOutcome::Completed {
            self.sync.failed = 0;
            self.sync.partial = 0;
            return;
        }
        if outcome == SyncOutcome::Partial {
            self.sync.partial += 1;
            if self.sync.partial >= PARTIAL_TRIES {
                return;
            }
        }
        self.sync.requested_uid = None;
        let wait = (RETRY_FIRST_MS << self.sync.failed.min(6)).min(RETRY_LONGEST_MS);
        self.sync.failed += 1;
        self.sync.retry_at = Some(self.mono() + wait);
    }

    /// When a download is next due.
    pub(crate) fn next_download_retry(&self) -> Option<u64> {
        self.sync.retry_at
    }

    pub(crate) fn download_retry_due(&mut self) {
        self.sync.retry_at = None;
    }

    fn download_done(&mut self, id: u64, outcome: SyncOutcome) {
        if self.sync.background == Some(id) {
            self.sync.background = None;
            self.keyboard_download_ended(outcome);
            self.dirty = true;
            return;
        }
        let Some((waited, step)) = self.sync.connect else { return };
        if waited != id {
            return;
        }
        self.sync.connect = None;
        if step == Step::Keyboard {
            self.keyboard_download_ended(outcome);
        }
        match step {
            // A failed download is not fatal: the local files are used. The
            // packs are pulled once, after the keyboard's pass.
            Step::Keyboard if self.deps.app.get(PACKS_PULLED_KEY) != Some(Value::Bool(true)) => {
                self.stage(ConnectStage::PullingPacks);
                let id = self.start_download(DownloadScope::Packs);
                self.sync.connect = Some((id, Step::Packs));
            }
            Step::Keyboard => self.finish_connect(),
            Step::Packs => {
                // A skipped or partial pull is tried at the next connect.
                if outcome == SyncOutcome::Completed
                    && let Err(err) = self.deps.app.set(PACKS_PULLED_KEY, Value::Bool(true))
                {
                    log::warn!("The pack pull could not be recorded: {err}");
                }
                self.finish_connect();
            }
        }
    }

    /// Downloads for a connected keyboard whose files were not asked for yet:
    /// sync became ready after it was opened.
    pub(crate) fn sync_auto_download(&mut self) {
        if !self.sync.ready
            || self.sync.background.is_some()
            || self.sync.retry_at.is_some()
            || self.mode() != Some(Mode::Device)
        {
            return;
        }
        let Some(uid) = self.keyboard.as_ref().map(|k| k.uid()) else { return };
        if uid == EMPTY_UID || uid.is_empty() || self.sync.requested_uid.as_deref() == Some(uid.as_str()) {
            return;
        }
        self.sync.requested_uid = Some(uid.clone());
        let id = self.start_download(DownloadScope::FavoritesAndKeyboard(uid));
        self.sync.background = Some(id);
        self.dirty = true;
    }
}
