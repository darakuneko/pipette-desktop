// SPDX-License-Identifier: GPL-2.0-or-later
//! When to lock an unlocked keyboard that is not used (`useAutoLock.ts`).

/// Any change of these restarts the timer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoLockInputs {
    pub unlocked: bool,
    pub minutes: u32,
    /// Counts the edits.
    pub activity: u64,
    /// The matrix tester, a typing test or view, or recording is on.
    pub suspended: bool,
}

#[derive(Debug, Default)]
pub struct AutoLock {
    inputs: AutoLockInputs,
    deadline_ms: Option<u64>,
}

impl AutoLock {
    pub fn update(&mut self, inputs: AutoLockInputs, now_ms: u64) {
        if inputs == self.inputs {
            return;
        }
        self.inputs = inputs;
        self.deadline_ms =
            (inputs.unlocked && !inputs.suspended).then(|| now_ms + u64::from(inputs.minutes) * 60_000);
    }

    pub fn deadline_ms(&self) -> Option<u64> {
        self.deadline_ms
    }

    /// Sets the timer again after a lock that failed. A change of the inputs
    /// replaces it.
    pub fn retry_at(&mut self, deadline_ms: u64) {
        if self.inputs.unlocked && !self.inputs.suspended {
            self.deadline_ms = Some(deadline_ms);
        }
    }

    /// True once when the time is up.
    pub fn fire(&mut self, now_ms: u64) -> bool {
        if self.deadline_ms.is_none_or(|deadline| now_ms < deadline) {
            return false;
        }
        self.deadline_ms = None;
        true
    }
}
