// SPDX-License-Identifier: GPL-2.0-or-later
//! Matrix events in press order. A tap-hold key is a tap or a hold only at
//! its release or after the tapping term, so the presses after it wait: the
//! analytics drops events that arrive with an earlier time than the last.
//!
//! The queue has no timer of its own: the owner calls [`MatrixAnalyticsQueue::expire`]
//! at [`MatrixAnalyticsQueue::next_deadline`].

use std::collections::VecDeque;

use crate::analytics::{AnalyticsEvent, AnalyticsHooks, MatrixAction, MatrixPress};
use crate::matrix::layers::MatrixKey;
use crate::matrix::press_duration::PressStart;

/// The longest a tap-hold press waits to be classified.
pub const MAX_TAP_HOLD_DEFER_MS: f64 = 1000.0;

#[derive(Debug, Clone)]
struct Pending {
    key: MatrixKey,
    start: PressStart,
    tapping_term_ms: f64,
    deadline_ms: f64,
}

#[derive(Debug, Clone)]
struct Item<P> {
    event: Option<AnalyticsEvent>,
    prepared: P,
    pending: Option<Pending>,
}

impl<P> Item<P> {
    /// Classifies a pending press, known at `at`.
    fn settle(&mut self, action: MatrixAction, at: f64) {
        if let Some(Pending { start, .. }) = self.pending.take() {
            self.event = Some(AnalyticsEvent::Matrix(MatrixPress {
                row: start.row,
                col: start.col,
                layer: start.layer,
                keycode: start.keycode,
                ts: start.ts_ms,
                action: Some(action),
                overlap: start.overlap,
                poll_gap_ms: start.poll_gap_ms,
                typed_ts: at,
            }));
        }
    }
}

/// A press queued behind a tap-hold one is sent by the keyboard no earlier
/// than that one is decided.
fn delay_typed_ts(event: &mut AnalyticsEvent, waited_until: &mut f64) {
    if let AnalyticsEvent::Matrix(press) = event {
        press.typed_ts = press.typed_ts.max(*waited_until);
        *waited_until = press.typed_ts;
    }
}

#[derive(Debug, Clone)]
pub struct MatrixAnalyticsQueue<P> {
    items: VecDeque<Item<P>>,
}

impl<P> Default for MatrixAnalyticsQueue<P> {
    fn default() -> Self {
        Self { items: VecDeque::new() }
    }
}

impl<P: Clone> MatrixAnalyticsQueue<P> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Queues an event that waits only for those before it.
    pub fn push_resolved(&mut self, event: AnalyticsEvent, prepared: P) {
        self.items.push_back(Item { event: Some(event), prepared, pending: None });
    }

    /// Queues a tap-hold press, to be a hold if it is not released before
    /// its deadline.
    pub fn push_pending(&mut self, prepared: P, start: PressStart, key: MatrixKey, tapping_term_ms: f64) {
        let deadline_ms = start.ts_ms + tapping_term_ms.min(MAX_TAP_HOLD_DEFER_MS);
        let pending = Pending { key, start, tapping_term_ms, deadline_ms };
        self.items.push_back(Item { event: None, prepared, pending: Some(pending) });
    }

    fn flush<H: AnalyticsHooks<Prepared = P>>(&mut self, hooks: &mut H) {
        let mut waited_until = f64::NEG_INFINITY;
        while self.items.front().is_some_and(|item| item.event.is_some()) {
            if let Some(Item { event: Some(mut event), prepared, .. }) = self.items.pop_front() {
                delay_typed_ts(&mut event, &mut waited_until);
                hooks.emit(prepared, event);
            }
        }
    }

    /// Classifies the pending press of `key` by how long it was held.
    pub fn resolve_release<H: AnalyticsHooks<Prepared = P>>(
        &mut self,
        key: MatrixKey,
        release_ts: f64,
        hooks: &mut H,
    ) {
        let Some(item) = self.items.iter_mut().find(|i| i.pending.as_ref().is_some_and(|p| p.key == key))
        else {
            return;
        };
        let Some(pending) = &item.pending else { return };
        let held = release_ts - pending.start.ts_ms;
        let action = if held < pending.tapping_term_ms { MatrixAction::Tap } else { MatrixAction::Hold };
        item.settle(action, release_ts);
        self.flush(hooks);
    }

    /// The next time a pending press becomes a hold.
    pub fn next_deadline(&self) -> Option<f64> {
        self.items.iter().filter_map(|i| i.pending.as_ref().map(|p| p.deadline_ms)).reduce(f64::min)
    }

    /// Makes every press whose deadline is at or before `now_ms` a hold, in
    /// deadline order.
    pub fn expire<H: AnalyticsHooks<Prepared = P>>(&mut self, now_ms: f64, hooks: &mut H) {
        while let Some(deadline) = self.next_deadline().filter(|&d| d <= now_ms) {
            if let Some(item) =
                self.items.iter_mut().find(|i| i.pending.as_ref().is_some_and(|p| p.deadline_ms == deadline))
            {
                item.settle(MatrixAction::Hold, deadline);
            }
            self.flush(hooks);
        }
    }

    /// Emits everything, the pending presses as holds.
    pub fn drain_all<H: AnalyticsHooks<Prepared = P>>(&mut self, hooks: &mut H) {
        let mut waited_until = f64::NEG_INFINITY;
        for mut item in self.items.drain(..) {
            let deadline = item.pending.as_ref().map_or(f64::NEG_INFINITY, |p| p.deadline_ms);
            item.settle(MatrixAction::Hold, deadline);
            if let Some(mut event) = item.event {
                delay_typed_ts(&mut event, &mut waited_until);
                hooks.emit(item.prepared, event);
            }
        }
    }

    /// Drops everything without emitting.
    pub fn dispose(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytics::KeystrokeKind;

    struct Actions(Vec<Option<MatrixAction>>);

    impl AnalyticsHooks for Actions {
        type Prepared = ();

        fn prepare(&mut self, _kind: KeystrokeKind, _window_focused: bool) -> Option<()> {
            None
        }

        fn emit(&mut self, _prepared: (), event: AnalyticsEvent) {
            if let AnalyticsEvent::Matrix(press) = event {
                self.0.push(press.action);
            }
        }
    }

    #[test]
    fn a_key_held_for_the_whole_tapping_term_is_a_hold() {
        let mut actions = Actions(Vec::new());
        let start =
            PressStart { ts_ms: 0.0, row: 0, col: 0, layer: 0, keycode: 0, overlap: None, poll_gap_ms: None };
        for release in [199.0, 200.0] {
            let mut queue = MatrixAnalyticsQueue::new();
            queue.push_pending((), start, (0, 0), 200.0);
            queue.resolve_release((0, 0), release, &mut actions);
        }
        assert_eq!(actions.0, [Some(MatrixAction::Tap), Some(MatrixAction::Hold)]);
    }
}
