// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard's entries and macros as the dialogs take them.

use pipette_session::{DynamicEntry, Keyboard, Mode};

use crate::editors::macros::draft::MacroSet;
use crate::editors::model::Entry;
use crate::picker::entries::EntryKind;

/// The entry `index` of `kind` as the keyboard holds it.
pub(super) fn entry(keyboard: &Keyboard, kind: EntryKind, index: usize) -> Option<Entry> {
    match kind {
        EntryKind::TapDance => keyboard.tap_dance(index).map(Entry::TapDance),
        EntryKind::Combo => keyboard.combo(index).map(Entry::Combo),
        EntryKind::KeyOverride => keyboard.key_override(index).map(Entry::KeyOverride),
        EntryKind::AltRepeatKey => keyboard.alt_repeat_key(index).map(Entry::AltRepeatKey),
        EntryKind::Macro => None,
    }
}

pub(super) fn entry_count(keyboard: &Keyboard, kind: EntryKind) -> usize {
    let counts = keyboard.dynamic_counts;
    match kind {
        EntryKind::TapDance => usize::from(counts.tap_dance),
        EntryKind::Combo => usize::from(counts.combo),
        EntryKind::KeyOverride => usize::from(counts.key_override),
        EntryKind::AltRepeatKey => usize::from(counts.alt_repeat_key),
        EntryKind::Macro => keyboard.data.macro_count,
    }
}

pub(super) fn macro_set(keyboard: &Keyboard, mode: Mode) -> MacroSet {
    let data = &keyboard.data;
    let set = MacroSet::new(
        &data.macro_buffer,
        data.macro_count,
        data.macro_buffer_size,
        data.vial_protocol as i32,
    );
    if mode == Mode::Device { set } else { set.of_file() }
}

pub(super) fn dynamic(entry: Entry) -> DynamicEntry {
    match entry {
        Entry::TapDance(e) => DynamicEntry::TapDance(e),
        Entry::Combo(e) => DynamicEntry::Combo(e),
        Entry::KeyOverride(e) => DynamicEntry::KeyOverride(e),
        Entry::AltRepeatKey(e) => DynamicEntry::AltRepeatKey(e),
    }
}
