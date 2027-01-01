// SPDX-License-Identifier: GPL-2.0-or-later
// The poll bookkeeping of UnlockDialog.tsx.

use pipette_vial::{
    HidError, MSG_LEN, ProtocolError, UNLOCK_MAX_CONSECUTIVE_ERRORS, UnlockStep, UnlockTracker,
};

fn answer(unlocked: u8, counter: u8) -> Result<[u8; MSG_LEN], ProtocolError> {
    let mut report = [0; MSG_LEN];
    report[0] = unlocked;
    report[2] = counter;
    Ok(report)
}

fn failure() -> Result<[u8; MSG_LEN], ProtocolError> {
    Err(HidError::ReadTimeout.into())
}

#[test]
fn counts_progress_down_from_the_largest_counter() {
    let mut tracker = UnlockTracker::default();
    assert_eq!((tracker.total(), tracker.progress()), (0, 0));
    assert_eq!(tracker.record(answer(0, 50)), UnlockStep::Waiting);
    assert_eq!(tracker.record(answer(0, 20)), UnlockStep::Waiting);
    assert_eq!((tracker.total(), tracker.progress()), (50, 30));
    // Releasing a key restarts the count.
    assert_eq!(tracker.record(answer(0, 50)), UnlockStep::Waiting);
    assert_eq!(tracker.progress(), 0);
    // Only the value 1 means unlocked.
    assert_eq!(tracker.record(answer(2, 1)), UnlockStep::Waiting);
    assert_eq!(tracker.record(answer(1, 0)), UnlockStep::Unlocked);
    assert_eq!(tracker.progress(), 50);
}

#[test]
fn disconnects_only_after_failures_in_a_row() {
    let mut tracker = UnlockTracker::default();
    for _ in 1..UNLOCK_MAX_CONSECUTIVE_ERRORS {
        assert_eq!(tracker.record(failure()), UnlockStep::Waiting);
    }
    assert_eq!(tracker.record(answer(0, 3)), UnlockStep::Waiting);
    for _ in 1..UNLOCK_MAX_CONSECUTIVE_ERRORS {
        assert_eq!(tracker.record(failure()), UnlockStep::Waiting);
    }
    assert_eq!(tracker.record(failure()), UnlockStep::Disconnected);
}
