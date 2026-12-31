// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test view's host, which the matrix poll feeds: the host follows
//! the frames with its own tracker and tags what is recorded of them, as it
//! tags the keys the view types into it.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use pipette_keycodes::KeycodeTable;
use pipette_typing_test::host::{Event, MatrixPoll, Outcome, TypingTestHost};
use pipette_typing_test::matrix::layers::{KeymapLookup, MatrixKey};
use pipette_typing_test::run_state::Now;
use pipette_typing_test::typing_test::Load;

use crate::ports::TypingRecorder;
use crate::shared::{guarded, lock};

/// What a typing test view gives the session
/// ([`crate::KeyboardCommands::set_typing_run`]). The view holds the same host
/// for what happens to it besides the matrix.
///
/// Whoever calls [`TypingTestHost::handle`] keeps the lock until the outcome's
/// events are with the recorder, so that they stay in order, and waits on no
/// ticket of the session while holding it. The view keeps the host's options
/// ([`Event::Options`]) up to date; the session names the keyboard. Keys of a
/// running test are not counted for the tray.
#[derive(Clone)]
pub struct TypingRun {
    pub host: Arc<Mutex<TypingTestHost>>,
    /// Given what an outcome of the session's calls asks of the view: a load,
    /// a result, a log or a paused test to keep. The events, the flush and the
    /// tray's keystrokes are the session's and taken out. Called on the
    /// session's thread, without the lock.
    pub on_outcome: Arc<dyn Fn(Outcome) + Send + Sync>,
}

/// The keyboard of the frames.
pub(crate) struct FrameKeyboard<'a> {
    pub keymap: &'a dyn KeymapLookup,
    pub keycodes: &'a KeycodeTable,
    pub tapping_term_ms: f64,
}

impl<'a> FrameKeyboard<'a> {
    /// The frame of an open view, which shows the layer indicator.
    pub(crate) fn poll(&self, pressed: &'a BTreeSet<MatrixKey>) -> MatrixPoll<'a> {
        MatrixPoll {
            pressed,
            keymap: self.keymap,
            keycodes: self.keycodes,
            tapping_term_ms: Some(self.tapping_term_ms),
            ambient: false,
        }
    }
}

/// Whether the view has anything to do for `outcome`.
fn asks_view(outcome: &Outcome) -> bool {
    !matches!(outcome.load, Load::Done)
        || outcome.save_result.is_some()
        || outcome.rename.is_some()
        || outcome.save_log.is_some()
        || outcome.save_memory.is_some()
        || outcome.clear_memory
}

impl TypingRun {
    /// Hands `event` to the host and does the session's part of the outcome.
    /// Returns the keystrokes to count for the tray.
    pub(crate) fn send(&self, event: Event<'_>, now: Now, recorder: &dyn TypingRecorder) -> u32 {
        let (strokes, rest) = {
            let mut host = lock(&self.host);
            let mut outcome = host.handle(event, now);
            for event in std::mem::take(&mut outcome.events) {
                recorder.event(event);
            }
            if let Some(uid) = outcome.flush_uid.take() {
                recorder.flush(&uid);
            }
            (std::mem::take(&mut outcome.rec_keystrokes), asks_view(&outcome).then_some(outcome))
        };
        if let Some(outcome) = rest {
            guarded(|| (self.on_outcome)(outcome));
        }
        strokes
    }

    /// How long until a pending tap-hold press is due.
    pub(crate) fn next_deadline_in(&self, monotonic_ms: u64) -> Option<u64> {
        lock(&self.host).next_matrix_deadline_in(monotonic_ms as f64).map(|wait| wait.ceil() as u64)
    }

    /// The layer the test's indicator shows.
    pub(crate) fn layer(&self) -> u32 {
        lock(&self.host).effective_layer()
    }
}
