// SPDX-License-Identifier: GPL-2.0-or-later
//! Following an unlock sequence: after `unlock_start`, poll repeatedly and
//! hand each result to an [`UnlockTracker`].
//!
//! The firmware (`vial_unlock_poll` in vial-qmk `quantum/vial.c`) counts
//! down once per poll that finds every unlock key held and comes more than
//! 100 ms after the last counted poll (or after `unlock_start`); any other
//! poll restarts the countdown, keys held or not. So wait
//! [`UNLOCK_POLL_INTERVAL`] before the first poll, count each later wait
//! from the end of the previous poll, and never send extra polls to catch up
//! after a delay.
//!
//! There is no way to cancel; the prompt ends by unlocking or by the keyboard
//! going away (which includes `unlock_start` failing).

use std::time::Duration;

use pipette_protocol::Report;

use crate::error::ProtocolError;

/// The wait before each poll (see the module documentation).
pub const UNLOCK_POLL_INTERVAL: Duration = Duration::from_millis(200);

/// Failed polls in a row after which the keyboard counts as disconnected.
pub const UNLOCK_MAX_CONSECUTIVE_ERRORS: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnlockStep {
    Waiting,
    Unlocked,
    Disconnected,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnlockTracker {
    total: u8,
    remaining: u8,
    consecutive_errors: u32,
}

impl UnlockTracker {
    pub fn record(&mut self, poll: Result<Report, ProtocolError>) -> UnlockStep {
        let Ok(response) = poll else {
            self.consecutive_errors = self.consecutive_errors.saturating_add(1);
            return if self.consecutive_errors >= UNLOCK_MAX_CONSECUTIVE_ERRORS {
                UnlockStep::Disconnected
            } else {
                UnlockStep::Waiting
            };
        };
        self.consecutive_errors = 0;
        self.remaining = response[2];
        self.total = self.total.max(self.remaining);
        if response[0] == 1 { UnlockStep::Unlocked } else { UnlockStep::Waiting }
    }

    /// The largest count seen; 0 before the first answer.
    pub fn total(&self) -> u8 {
        self.total
    }

    /// Ticks done out of [`Self::total`].
    pub fn progress(&self) -> u8 {
        self.total.saturating_sub(self.remaining)
    }
}
