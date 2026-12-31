// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard's macros as it holds them and as they are being edited: what
//! the buffer to write is, how much of the memory it takes, what keeps it from
//! being written, and what a change from outside does to unsaved actions.
//!
//! A macro nothing was done to is written back with the bytes it had. So a
//! macro holding something the editor cannot show stays as it is: it can only
//! be cleared.

use pipette_keyboard_data::MacroAction;
use pipette_keyboard_data::macros::{
    buffer_to_bytes, deserialize_macro, is_valid_macro_text, pad_macro_buffer, serialize_action,
    serialize_macro, split_macro_buffer,
};

/// One macro.
#[derive(Clone, Debug)]
struct Slot {
    /// The bytes the keyboard holds, without the ending 0.
    saved: Vec<f64>,
    /// The actions those bytes stand for.
    parsed: Vec<MacroAction>,
    actions: Vec<MacroAction>,
    /// The user did something to it since it was read.
    touched: bool,
    /// The bytes hold more than the actions say.
    locked: bool,
}

/// Whether `actions` stand for every byte of `bytes`.
fn shows_all(bytes: &[f64], actions: &[MacroAction], protocol: f64) -> bool {
    let written: Vec<f64> = actions
        .iter()
        .flat_map(|action| match action {
            // Text is read one byte to a UTF-16 unit.
            MacroAction::Text(text) => text.utf16_units().into_iter().map(f64::from).collect(),
            _ => serialize_action(action, protocol),
        })
        .collect();
    written == bytes
}

impl Slot {
    fn new(saved: Vec<f64>, protocol: f64) -> Self {
        let parsed = deserialize_macro(&saved, protocol);
        let locked = !shows_all(&saved, &parsed, protocol);
        Self { saved, actions: parsed.clone(), parsed, touched: false, locked }
    }

    fn unsaved(&self) -> bool {
        self.touched && (self.locked || self.actions != self.parsed)
    }

    /// The bytes a Save writes for it.
    fn bytes(&self, protocol: f64) -> Vec<f64> {
        if self.unsaved() { serialize_macro(&self.actions, protocol) } else { self.saved.clone() }
    }
}

/// The actions of a macro without those of no keys.
fn without_empty(actions: &[MacroAction]) -> Vec<MacroAction> {
    actions.iter().filter(|a| a.keycodes().is_none_or(|k| !k.is_empty())).cloned().collect()
}

/// A macro whose text holds characters the keyboard cannot type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidText {
    pub index: usize,
    /// The characters, each once.
    pub characters: String,
}

/// What a Save writes.
#[derive(Clone, Debug, PartialEq)]
pub struct MacroWrite {
    /// The whole macro memory: each macro ended by a 0, then 0 to the end. The
    /// firmware plays no macro unless its last byte is 0.
    pub buffer: Vec<u8>,
    /// The actions of every macro; `None` when some macro holds more than its
    /// actions say, so that only the buffer tells what it is.
    pub macros: Option<Vec<Vec<MacroAction>>>,
}

#[derive(Clone, Debug)]
pub struct MacroSet {
    protocol: f64,
    buffer_size: usize,
    /// The keyboard holds no more than `buffer_size` bytes.
    limited: bool,
    slots: Vec<Slot>,
}

impl MacroSet {
    /// The `count` macros of `buffer`.
    pub fn new(buffer: &[f64], count: usize, buffer_size: usize, vial_protocol: i32) -> Self {
        let protocol = f64::from(vial_protocol);
        let mut bytes = split_macro_buffer(buffer, count);
        bytes.resize(count, Vec::new());
        let slots = bytes.into_iter().map(|b| Slot::new(b, protocol)).collect();
        Self { protocol, buffer_size, limited: true, slots }
    }

    /// The macros of a keyboard opened from a file, whose size is only what
    /// its macros took there: any length is taken, and loading the file into
    /// a keyboard checks it.
    pub fn of_file(mut self) -> Self {
        self.limited = false;
        self
    }

    pub fn count(&self) -> usize {
        self.slots.len()
    }

    pub fn actions(&self, index: usize) -> &[MacroAction] {
        self.slots.get(index).map_or(&[], |slot| &slot.actions)
    }

    /// The macro holds something that cannot be shown, and was not cleared.
    pub fn is_locked(&self, index: usize) -> bool {
        self.slots.get(index).is_some_and(|slot| slot.locked && !slot.touched)
    }

    /// The bytes of a locked macro, which tell what it holds.
    pub fn locked_bytes(&self, index: usize) -> Option<Vec<u8>> {
        let slot = self.is_locked(index).then(|| self.slots.get(index)).flatten()?;
        Some(buffer_to_bytes(&slot.saved))
    }

    /// Takes new actions of a macro. A locked one takes none.
    pub fn set(&mut self, index: usize, actions: Vec<MacroAction>) -> bool {
        !self.is_locked(index) && self.replace(index, actions)
    }

    /// Takes away everything a macro holds, shown or not.
    pub fn clear(&mut self, index: usize) -> bool {
        self.replace(index, Vec::new())
    }

    fn replace(&mut self, index: usize, actions: Vec<MacroAction>) -> bool {
        let Some(slot) = self.slots.get_mut(index) else { return false };
        slot.actions = actions;
        slot.touched = true;
        true
    }

    /// Puts every macro back to what the keyboard holds.
    pub fn revert(&mut self) {
        for slot in &mut self.slots {
            slot.actions.clone_from(&slot.parsed);
            slot.touched = false;
        }
    }

    /// The keyboard now holds `buffer`: the macros with unsaved actions keep
    /// them, the others follow. Answers which ones show something else now.
    pub fn follow(&mut self, buffer: &[f64]) -> Vec<usize> {
        let mut bytes = split_macro_buffer(buffer, self.count());
        bytes.resize(self.count(), Vec::new());
        let mut replaced = Vec::new();
        for (index, (slot, bytes)) in self.slots.iter_mut().zip(bytes).enumerate() {
            if bytes == slot.saved {
                continue;
            }
            let new = Slot::new(bytes, self.protocol);
            if slot.unsaved() && slot.actions != new.parsed {
                slot.saved = new.saved;
                slot.parsed = new.parsed;
                slot.locked = new.locked;
            } else {
                if slot.actions != new.parsed {
                    replaced.push(index);
                }
                *slot = new;
            }
        }
        replaced
    }

    fn buffer(&self) -> Vec<f64> {
        let mut buffer = Vec::new();
        for slot in &self.slots {
            buffer.extend(slot.bytes(self.protocol));
            buffer.push(0.);
        }
        buffer
    }

    /// The bytes all macros take together, each with its ending 0.
    pub fn memory_used(&self) -> usize {
        self.slots.iter().map(|slot| slot.bytes(self.protocol).len() + 1).sum()
    }

    pub fn memory_size(&self) -> usize {
        self.buffer_size
    }

    /// Whether the keyboard can hold the macros.
    pub fn fits(&self) -> bool {
        !self.limited || self.memory_used() <= self.buffer_size
    }

    /// The edited macros whose text the keyboard cannot type.
    pub fn invalid_texts(&self) -> Vec<InvalidText> {
        let invalid = |(index, slot): (usize, &Slot)| {
            let mut characters = String::new();
            for action in slot.actions.iter().filter(|_| slot.unsaved()) {
                if let MacroAction::Text(text) = action
                    && !is_valid_macro_text(text)
                {
                    for c in text.to_string_lossy().chars().filter(|c| !(' '..='~').contains(c)) {
                        if !characters.contains(c) {
                            characters.push(c);
                        }
                    }
                }
            }
            (!characters.is_empty()).then_some(InvalidText { index, characters })
        };
        self.slots.iter().enumerate().filter_map(invalid).collect()
    }

    /// What to write, or nothing while the set may not be written.
    pub fn write(&self) -> Option<MacroWrite> {
        if !self.fits() || !self.invalid_texts().is_empty() {
            return None;
        }
        let locked = (0..self.count()).any(|index| self.is_locked(index));
        let macros = (!locked).then(|| self.slots.iter().map(|s| without_empty(&s.actions)).collect());
        let content = self.buffer();
        // Never cut: a file's macros may have grown past what they took.
        let length = content.len().max(self.buffer_size);
        let buffer = buffer_to_bytes(&pad_macro_buffer(&content, length));
        Some(MacroWrite { buffer, macros })
    }
}
