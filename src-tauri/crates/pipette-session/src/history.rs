// SPDX-License-Identifier: GPL-2.0-or-later
//! The undo and redo history of the keymap (`useKeymapHistory.ts` and the
//! decisions of `use-keymap-history-actions.ts`).

use std::collections::HashMap;
use std::sync::Arc;

use crate::keyboard::Slot;

/// Which part of a masked keycode an edit changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskPart {
    Inner,
    Outer,
}

/// One keycode replaced by another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub layer: u8,
    pub slot: Slot,
    pub old: i64,
    pub new: i64,
    pub mask_part: Option<MaskPart>,
}

/// One undo step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Single(Change),
    Batch(Vec<Change>),
}

impl Step {
    pub fn changes(&self) -> &[Change] {
        match self {
            Step::Single(change) => std::slice::from_ref(change),
            Step::Batch(changes) => changes,
        }
    }
}

/// A step on one of the stacks; `id` tells it from an equal one.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub step: Step,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Undo,
    Redo,
}

impl Direction {
    /// The keycode a step in this direction writes for `change`.
    pub fn keycode(self, change: &Change) -> i64 {
        match self {
            Direction::Undo => change.old,
            Direction::Redo => change.new,
        }
    }
}

/// The changes of `step` in the order a step applies them: a batch is undone
/// last change first.
pub fn changes_in_order(step: &Step, direction: Direction) -> Vec<Change> {
    let mut changes = step.changes().to_vec();
    if direction == Direction::Undo {
        changes.reverse();
    }
    changes
}

/// The writes of a batch in the order that makes a locked keyboard ask for
/// the unlock before anything is written: the encoders that get a reset
/// keycode, the keys as one bulk write, then the other encoders.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct BatchOrder {
    pub reset_encoders: Vec<Change>,
    pub keys: Vec<Change>,
    pub other_encoders: Vec<Change>,
}

pub fn order_batch(changes: &[Change], direction: Direction, is_reset: impl Fn(i64) -> bool) -> BatchOrder {
    let mut order = BatchOrder::default();
    for &change in changes {
        match change.slot {
            Slot::Key { .. } => order.keys.push(change),
            Slot::Encoder { .. } if is_reset(direction.keycode(&change)) => order.reset_encoders.push(change),
            Slot::Encoder { .. } => order.other_encoders.push(change),
        }
    }
    order
}

/// The keycode the entry on top of a stack would write at `slot` of `layer`,
/// for the popover's Undo and Redo and the middle-click undo. `None` for a
/// batch or another place.
pub fn keycode_at_place(
    top: Option<&Entry>,
    layer: u8,
    slot: Option<Slot>,
    direction: Direction,
) -> Option<i64> {
    match (&top?.step, slot?) {
        (Step::Single(change), slot) if change.layer == layer && change.slot == slot => {
            Some(direction.keycode(change))
        }
        _ => None,
    }
}

/// Whether every place of `step` still holds what the step left there before
/// a move in `direction`, reading the places with `keycode_at`. Writes made
/// past the history leave it false.
pub fn still_holds(step: &Step, direction: Direction, keycode_at: impl Fn(u8, Slot) -> i64) -> bool {
    // A step may write one place more than once: a redo left the last of its
    // new values there, an undo, which runs backwards, the first of its old.
    let mut left = HashMap::new();
    for change in step.changes() {
        let place = (change.layer, change.slot);
        match direction {
            Direction::Undo => {
                left.insert(place, change.new);
            }
            Direction::Redo => {
                left.entry(place).or_insert(change.old);
            }
        }
    }
    left.into_iter().all(|((layer, slot), code)| keycode_at(layer, slot) == code)
}

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Arc<Entry>>,
    redo: Vec<Arc<Entry>>,
    max: usize,
    next_id: u64,
}

fn move_entry(id: u64, from: &mut Vec<Arc<Entry>>, to: &mut Vec<Arc<Entry>>) -> bool {
    let Some(index) = from.iter().rposition(|entry| entry.id == id) else { return false };
    let entry = from.remove(index);
    to.push(entry);
    true
}

impl History {
    pub fn new(max: usize) -> Self {
        Self { max, ..Self::default() }
    }

    pub fn set_max(&mut self, max: usize) {
        self.max = max;
    }

    /// Puts a step on the undo stack and empties the redo stack.
    pub fn push(&mut self, step: Step) {
        self.next_id += 1;
        self.undo.push(Arc::new(Entry { id: self.next_id, step }));
        let excess = self.undo.len().saturating_sub(self.max);
        self.undo.drain(..excess);
        self.redo.clear();
    }

    /// Moves an entry of the undo stack to the redo stack; false when it is
    /// not there any more.
    pub fn undo(&mut self, id: u64) -> bool {
        move_entry(id, &mut self.undo, &mut self.redo)
    }

    pub fn redo(&mut self, id: u64) -> bool {
        move_entry(id, &mut self.redo, &mut self.undo)
    }

    /// Drops an entry of either stack.
    pub fn discard(&mut self, id: u64) {
        self.undo.retain(|entry| entry.id != id);
        self.redo.retain(|entry| entry.id != id);
    }

    pub fn top(&self, direction: Direction) -> Option<&Arc<Entry>> {
        match direction {
            Direction::Undo => self.undo.last(),
            Direction::Redo => self.redo.last(),
        }
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}
