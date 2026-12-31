// SPDX-License-Identifier: GPL-2.0-or-later
//! Lighting writes, one at a time. While a write is on its way, a later value
//! of the same kind takes the place of the one still waiting, so a moving
//! slider neither piles up writes nor loses its last value. The writes go on
//! when the view that made them is closed, and only to the connection they
//! were made on.

use std::collections::VecDeque;
use std::mem::discriminant;
use std::sync::Arc;

use gpui_kit::{Context, EventEmitter};
use pipette_session::{EditError, LightingChange, SessionHandle, Snapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Change(LightingChange),
    /// Stores what the keyboard shows.
    Save,
}

/// Adds `op`, in place of a waiting change of its kind. Nothing moves past a
/// save.
fn queue(waiting: &mut VecDeque<Op>, op: Op) {
    if let Op::Change(change) = op {
        let after_save = waiting.iter().rposition(|w| *w == Op::Save).map_or(0, |at| at + 1);
        let same = (after_save..waiting.len()).find(
            |&at| matches!(waiting[at], Op::Change(other) if discriminant(&other) == discriminant(&change)),
        );
        if let Some(at) = same {
            waiting.remove(at);
        }
    }
    waiting.push_back(op);
}

pub enum LightingEvent {
    /// The keyboard has stored its lighting.
    Saved,
    /// A write failed: the keyboard may not show what was asked for.
    Failed,
    /// Nothing is left to write.
    Idle,
}

pub struct LightingWriter {
    session: SessionHandle,
    snapshot: Arc<Snapshot>,
    waiting: VecDeque<Op>,
    writing: bool,
}

impl EventEmitter<LightingEvent> for LightingWriter {}

impl LightingWriter {
    pub fn new(session: SessionHandle, snapshot: Arc<Snapshot>) -> Self {
        Self { session, snapshot, waiting: VecDeque::new(), writing: false }
    }

    pub fn idle(&self) -> bool {
        !self.writing && self.waiting.is_empty()
    }

    pub fn change(&mut self, change: LightingChange, cx: &mut Context<Self>) {
        queue(&mut self.waiting, Op::Change(change));
        self.pump(cx);
    }

    /// Stores the lighting once the changes before have been written.
    pub fn save(&mut self, cx: &mut Context<Self>) {
        queue(&mut self.waiting, Op::Save);
        self.pump(cx);
    }

    fn pump(&mut self, cx: &mut Context<Self>) {
        if self.writing {
            return;
        }
        let Some(op) = self.waiting.pop_front() else { return };
        self.writing = true;
        let commands = self.session.on(&self.snapshot);
        let ticket = match op {
            Op::Change(change) => commands.set_lighting(change),
            Op::Save => commands.save_lighting(),
        };
        // Held, so that what waits is written after the view is gone.
        let this = cx.entity();
        cx.spawn(async move |_, cx| {
            let result = ticket.await;
            this.update(cx, |this, cx| {
                this.writing = false;
                match result {
                    Ok(Ok(())) => {
                        if op == Op::Save {
                            cx.emit(LightingEvent::Saved);
                        }
                    }
                    Ok(Err(err)) => this.failed(&err, cx),
                    Err(_) => this.failed(&EditError::NotConnected, cx),
                }
                this.pump(cx);
                if this.idle() {
                    cx.emit(LightingEvent::Idle);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn failed(&mut self, err: &EditError, cx: &mut Context<Self>) {
        log::error!("The lighting could not be written: {err}");
        // A save must not store what did not arrive.
        self.waiting.retain(|op| *op != Op::Save);
        if matches!(err, EditError::NotConnected | EditError::ConnectionChanged) {
            self.waiting.clear();
        }
        cx.emit(LightingEvent::Failed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LightingChange::{BacklightBrightness, BacklightEffect};

    #[test]
    fn a_later_value_takes_the_place_of_a_waiting_one() {
        let mut waiting = VecDeque::new();
        for change in
            [BacklightBrightness(1), BacklightEffect(1), BacklightBrightness(2), BacklightBrightness(3)]
        {
            queue(&mut waiting, Op::Change(change));
        }
        assert_eq!(waiting, [Op::Change(BacklightEffect(1)), Op::Change(BacklightBrightness(3))]);
    }

    #[test]
    fn nothing_moves_past_a_save() {
        let mut waiting = VecDeque::new();
        queue(&mut waiting, Op::Change(BacklightBrightness(1)));
        queue(&mut waiting, Op::Save);
        queue(&mut waiting, Op::Change(BacklightBrightness(2)));
        queue(&mut waiting, Op::Change(BacklightBrightness(3)));
        assert_eq!(
            waiting,
            [Op::Change(BacklightBrightness(1)), Op::Save, Op::Change(BacklightBrightness(3))]
        );
    }
}
