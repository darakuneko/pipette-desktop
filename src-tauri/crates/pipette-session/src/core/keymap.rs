// SPDX-License-Identifier: GPL-2.0-or-later
//! Writing keycodes, with the undo history they leave: picks, paste, swap,
//! undo, redo and the rewrite of a Key Label layout.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use pipette_js_json::Object;
use pipette_keycodes::{KeymapRewriteTable, rewrite_numeric_keycode};

use super::unlock::Needs;
use super::{BatchResult, BulkWriteError, Core, EditError, EditResult, max_history};
use crate::history::{Change, Direction, Entry, MaskPart, Step, changes_in_order, order_batch, still_holds};
use crate::keyboard::Slot;
use crate::ticket::Reply;

/// The one Key Label rewrite that may be on its way: a second one, planned
/// against the same keymap, would apply the layout twice. Ends on drop.
#[derive(Debug)]
pub struct RewriteRun(Arc<AtomicBool>);

impl RewriteRun {
    pub(crate) fn start(running: &Arc<AtomicBool>) -> Option<Self> {
        (!running.swap(true, Ordering::SeqCst)).then(|| Self(Arc::clone(running)))
    }
}

impl Drop for RewriteRun {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// One key of a bulk write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyWrite {
    pub layer: u8,
    pub row: u8,
    pub col: u8,
    pub keycode: u16,
}

/// One encoder direction of a bulk write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncoderWrite {
    pub layer: u8,
    pub index: u8,
    /// 0 clockwise, 1 counterclockwise.
    pub direction: u8,
    pub keycode: u16,
}

#[derive(Clone, Debug)]
pub struct SetKeysOptions {
    /// Records the keys that land as one undo step.
    pub record: bool,
    /// Stops before the next key once true.
    pub stop: Option<Arc<AtomicBool>>,
}

impl Default for SetKeysOptions {
    fn default() -> Self {
        Self { record: true, stop: None }
    }
}

/// The places of a record, keyed `"a,b,c"`, with their keycodes.
fn places(record: &Object) -> Vec<([u8; 3], i64)> {
    record
        .iter()
        .filter_map(|(key, value)| {
            let key = key.to_string_lossy();
            let mut parts = key.split(',').map(str::parse::<u8>);
            let place = [parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?];
            match value {
                pipette_js_json::Value::Number(n) if n.fract() == 0.0 => Some((place, *n as i64)),
                _ => None,
            }
        })
        .collect()
}

impl Core {
    fn current(&self, layer: u8, slot: Slot) -> i64 {
        self.keyboard.as_ref().and_then(|k| k.keycode_of(layer, slot)).unwrap_or(0)
    }

    /// Puts a step on the undo stack, which keeps as many as configured.
    fn record(&mut self, step: Step) {
        self.history.set_max(max_history(self.deps.app.as_ref()));
        self.history.push(step);
    }

    fn change(&self, layer: u8, slot: Slot, new: i64, mask_part: Option<MaskPart>) -> Change {
        Change { layer, slot, old: self.current(layer, slot), new, mask_part }
    }

    /// Whether the keyboard has every one of these places.
    fn has_places(&self, places: impl IntoIterator<Item = (u8, Slot)>) -> EditResult {
        let keyboard = self.keyboard.as_ref().ok_or(EditError::NotConnected)?;
        let all = places.into_iter().all(|(layer, slot)| keyboard.has_place(layer, slot));
        all.then_some(()).ok_or(EditError::NoSuchPlace)
    }

    /// Writes one keycode and shows it.
    fn write_slot(&mut self, layer: u8, slot: Slot, keycode: i64) -> EditResult {
        if self.live() {
            let code = u16::try_from(keycode).map_err(|_| EditError::InvalidKeycode)?;
            self.send(|p| match slot {
                Slot::Key { row, col } => p.set_keycode(layer, row, col, code),
                Slot::Encoder { index, direction } => p.set_encoder(layer, index, direction, code),
            })?;
        }
        self.keyboard_mut().ok_or(EditError::NotConnected)?.put_keycode(layer, slot, keycode);
        if matches!(slot, Slot::Key { .. }) {
            self.keymap_changed();
        }
        self.edited();
        Ok(())
    }

    /// One pick on a selected key or encoder.
    pub(crate) fn set_keycode(
        &mut self,
        layer: u8,
        slot: Slot,
        keycode: u16,
        mask_part: Option<MaskPart>,
        reply: Reply<EditResult>,
    ) {
        let needs = move |core: &Core| Needs::unlock_if(core.any_reset([i64::from(keycode)]));
        self.submit_unlocked(needs, false, move |core, gate| {
            let result = gate.and_then(|()| {
                core.has_places([(layer, slot)])?;
                let change = core.change(layer, slot, i64::from(keycode), mask_part);
                core.write_slot(layer, slot, change.new)?;
                core.record(Step::Single(change));
                Ok(())
            });
            reply.send(result);
        });
    }

    /// The keys of a bulk write, stopping at the first failure. What landed
    /// is returned with it.
    fn write_keys(
        &mut self,
        changes: &[Change],
        direction: Direction,
        stop: Option<&AtomicBool>,
    ) -> (Vec<Change>, Option<EditError>) {
        let mut landed = Vec::new();
        for &change in changes {
            if stop.is_some_and(|stop| stop.load(Ordering::SeqCst)) {
                return (landed, Some(EditError::Stopped));
            }
            if let Err(err) = self.write_slot(change.layer, change.slot, direction.keycode(&change)) {
                return (landed, Some(err));
            }
            landed.push(change);
        }
        (landed, None)
    }

    /// Paste and other writes of several keys at once.
    pub(crate) fn set_keycodes(
        &mut self,
        writes: Vec<KeyWrite>,
        options: SetKeysOptions,
        reply: Reply<Result<(), BulkWriteError>>,
    ) {
        let writes =
            writes.into_iter().map(|w| (w.layer, Slot::Key { row: w.row, col: w.col }, w.keycode)).collect();
        self.write_many(writes, options, reply);
    }

    pub(crate) fn set_encoders(
        &mut self,
        writes: Vec<EncoderWrite>,
        stop: Option<Arc<AtomicBool>>,
        reply: Reply<Result<(), BulkWriteError>>,
    ) {
        let writes = writes
            .into_iter()
            .map(|w| (w.layer, Slot::Encoder { index: w.index, direction: w.direction }, w.keycode))
            .collect();
        self.write_many(writes, SetKeysOptions { record: false, stop }, reply);
    }

    fn write_many(
        &mut self,
        writes: Vec<(u8, Slot, u16)>,
        options: SetKeysOptions,
        reply: Reply<Result<(), BulkWriteError>>,
    ) {
        if writes.is_empty() {
            reply.send(Ok(()));
            return;
        }
        // One reset keycode makes the whole list wait, so that a cancelled
        // unlock leaves nothing written.
        let codes: Vec<i64> = writes.iter().map(|&(_, _, code)| i64::from(code)).collect();
        let stop = options.stop.clone();
        let needs = move |core: &Core| {
            if stop.as_ref().is_some_and(|stop| stop.load(Ordering::SeqCst)) {
                Needs::Nothing
            } else {
                Needs::unlock_if(core.any_reset(codes.iter().copied()))
            }
        };
        self.submit_unlocked(needs, false, move |core, gate| {
            let checked =
                gate.and_then(|()| core.has_places(writes.iter().map(|&(layer, slot, _)| (layer, slot))));
            let result = match checked {
                Err(cause) => Err(BulkWriteError { applied: 0, cause }),
                Ok(()) => {
                    let changes: Vec<_> = writes
                        .iter()
                        .map(|&(layer, slot, code)| core.change(layer, slot, i64::from(code), None))
                        .collect();
                    let (landed, error) = core.write_keys(&changes, Direction::Redo, options.stop.as_deref());
                    let applied = landed.len();
                    if options.record && applied > 0 {
                        core.record(Step::Batch(landed));
                    }
                    error.map_or(Ok(()), |cause| Err(BulkWriteError { applied, cause }))
                }
            };
            reply.send(result);
        });
    }

    /// Empties the history in the queue's order.
    pub(crate) fn clear_history(&mut self, reply: Reply<EditResult>) {
        self.submit_unlocked(
            |_| Needs::Nothing,
            false,
            move |core, gate| {
                let result = gate.map(|()| {
                    core.history.clear();
                    core.dirty = true;
                });
                reply.send(result);
            },
        );
    }

    /// Writes a batch: the encoders that get a reset keycode, the keys, then
    /// the other encoders.
    fn write_batch(&mut self, changes: &[Change], direction: Direction) -> (Vec<Change>, Option<EditError>) {
        let order = order_batch(changes, direction, |code| self.any_reset([code]));
        let mut landed = Vec::new();
        for part in [order.reset_encoders, order.keys, order.other_encoders] {
            let (done, error) = self.write_keys(&part, direction, None);
            landed.extend(done);
            if error.is_some() {
                return (landed, error);
            }
        }
        (landed, None)
    }

    /// Exchanges the keycodes of two places of a layer.
    pub(crate) fn swap_keys(&mut self, layer: u8, from: Slot, to: Slot, reply: Reply<BatchResult>) {
        let needs = move |core: &Core| {
            Needs::unlock_if(core.any_reset([core.current(layer, from), core.current(layer, to)]))
        };
        self.submit_unlocked(needs, false, move |core, gate| {
            let checked = gate.and_then(|()| core.has_places([(layer, from), (layer, to)]));
            let result = match checked {
                Err(error) => BatchResult::failed(error),
                Ok(()) => {
                    let (a, b) = (core.current(layer, from), core.current(layer, to));
                    if a == b {
                        BatchResult::default()
                    } else {
                        let changes = [core.change(layer, from, b, None), core.change(layer, to, a, None)];
                        let (landed, error) = core.write_batch(&changes, Direction::Redo);
                        // The writes are not atomic: what landed is one step.
                        if !landed.is_empty() {
                            core.record(Step::Batch(landed.clone()));
                        }
                        BatchResult { landed, error }
                    }
                }
            };
            reply.send(result);
        });
    }

    fn top(&self, direction: Direction) -> Option<Arc<Entry>> {
        self.history.top(direction).cloned()
    }

    /// Whether the places of `entry` hold what it left there.
    fn applies(&self, entry: &Entry, direction: Direction) -> bool {
        still_holds(&entry.step, direction, |layer, slot| self.current(layer, slot))
    }

    /// Applies the step on top of a stack as it is at this command's turn, so
    /// that an undo asked for after a pick still waiting undoes that pick.
    /// With `expected`, only when that entry is on top then. A step whose
    /// places were written past the history is dropped instead of applied.
    pub(crate) fn history_step(
        &mut self,
        direction: Direction,
        expected: Option<u64>,
        reply: Reply<BatchResult>,
    ) {
        let asked = expected.or_else(|| self.top(direction).map(|e| e.id));
        let needs = move |core: &Core| {
            let top = core.top(direction).filter(|e| expected.is_none_or(|id| id == e.id));
            let Some(entry) = top.filter(|e| core.applies(e, direction)) else { return Needs::Nothing };
            Needs::unlock_if(core.any_reset(entry.step.changes().iter().map(|c| direction.keycode(c))))
        };
        self.submit_unlocked(needs, false, move |core, gate| {
            let result = match gate {
                Err(error) => BatchResult::failed(error),
                Ok(()) => match core.top(direction) {
                    Some(entry) if expected.is_none_or(|id| id == entry.id) => {
                        if core.applies(&entry, direction) {
                            core.apply_step(&entry.step, entry.id, direction)
                        } else {
                            core.history.discard(entry.id);
                            core.dirty = true;
                            BatchResult::failed(EditError::HistoryChanged)
                        }
                    }
                    // There was nothing to step over when it was asked for,
                    // and there is nothing now.
                    None if asked.is_none() => BatchResult::default(),
                    _ => BatchResult::failed(EditError::HistoryChanged),
                },
            };
            reply.send(result);
        });
    }

    fn apply_step(&mut self, step: &Step, id: u64, direction: Direction) -> BatchResult {
        let changes = changes_in_order(step, direction);
        let (landed, error) = match step {
            Step::Single(_) => self.write_keys(&changes, direction, None),
            Step::Batch(_) => self.write_batch(&changes, direction),
        };
        self.dirty = true;
        if error.is_some() {
            // A step that landed in part leaves the stacks describing
            // keycodes the keyboard no longer has.
            if !landed.is_empty() {
                self.history.clear();
            }
            return BatchResult { landed, error };
        }
        let committed = match direction {
            Direction::Undo => self.history.undo(id),
            Direction::Redo => self.history.redo(id),
        };
        let landed = if committed { step.changes().to_vec() } else { Vec::new() };
        BatchResult { landed, error: None }
    }

    /// Rewrites every keycode a layout's table changes. No undo step is kept:
    /// once anything has landed the history is emptied.
    pub(crate) fn rewrite_keymap(
        &mut self,
        table: KeymapRewriteTable,
        running: RewriteRun,
        reply: Reply<BatchResult>,
    ) {
        self.submit_write(move |core, gate| {
            let result = match (gate, core.keyboard.as_ref()) {
                (Err(error), _) => BatchResult::failed(error),
                (Ok(()), None) => BatchResult::failed(EditError::NotConnected),
                (Ok(()), Some(keyboard)) => {
                    let records = [
                        (places(&keyboard.data.keymap), false),
                        (places(&keyboard.data.encoder_layout), true),
                    ];
                    let mut changes = Vec::new();
                    for (record, encoder) in records {
                        for ([layer, a, b], old) in record {
                            let new = rewrite_numeric_keycode(&keyboard.table, old, &table);
                            if new == old {
                                continue;
                            }
                            let slot = if encoder {
                                Slot::Encoder { index: a, direction: b }
                            } else {
                                Slot::Key { row: a, col: b }
                            };
                            changes.push(Change { layer, slot, old, new, mask_part: None });
                        }
                    }
                    let (landed, error) = core.write_keys(&changes, Direction::Redo, None);
                    if !landed.is_empty() {
                        core.history.clear();
                    }
                    BatchResult { landed, error }
                }
            };
            drop(running);
            reply.send(result);
        });
    }
}
