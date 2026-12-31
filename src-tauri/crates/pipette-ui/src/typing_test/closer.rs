// SPDX-License-Identifier: GPL-2.0-or-later
//! The end of a screen's part in its run, which needs no view: the
//! application ends it before its quit ends the session, and before another
//! screen takes the session over.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use pipette_session::{Clock, SessionHandle, Snapshot};
use pipette_typing_test::host::Event;

use super::ports::{Keeper, SharedHost, now};

#[derive(Clone)]
pub struct TypingCloser {
    pub(super) host: SharedHost,
    pub(super) keeper: Arc<Keeper>,
    pub(super) clock: Arc<dyn Clock>,
    /// The session with what it showed when the screen joined it: its
    /// commands are for that keyboard only.
    pub(super) session: Option<(SessionHandle, Arc<Snapshot>)>,
    closed: Arc<AtomicBool>,
}

impl TypingCloser {
    pub(super) fn new(
        host: SharedHost,
        keeper: Arc<Keeper>,
        clock: Arc<dyn Clock>,
        session: Option<SessionHandle>,
    ) -> Self {
        let session = session.map(|session| {
            let snapshot = session.snapshot();
            (session, snapshot)
        });
        Self { host, keeper, clock, session, closed: Arc::default() }
    }

    /// Saves a run whose time is up, hands on what is to be kept and takes
    /// the session out of the typing mode. Only the first call does anything.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some((session, snapshot)) = &self.session {
            let commands = session.on(snapshot);
            commands.set_typing_run(None);
            commands.set_typing_mode(None);
            commands.set_base_layer(0);
        }
        let now = now(self.clock.as_ref());
        // Needs nothing from the view: a load asked for is dropped.
        let _ = self.keeper.run(&self.host, Event::Tick, now);
        let _ = self.keeper.run(&self.host, Event::Close, now);
    }
}
