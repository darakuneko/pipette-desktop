// SPDX-License-Identifier: GPL-2.0-or-later
//! What a dialog takes and reports, and what differs by the kind of entry.

use gpui_kit::AnyView;

use crate::editors::model::Entry;
use crate::picker::PickerProps;
use crate::picker::entries::EntryKind;

#[derive(Clone)]
pub struct EntryDialogProps {
    /// Changes with another keyboard or connection, whose entries are other
    /// entries.
    pub session: u64,
    pub index: usize,
    /// The entry as the keyboard holds it.
    pub entry: Entry,
    /// The picker's keycodes, view and tiles; the dialog turns off what only
    /// the keymap editor's picker offers.
    pub picker: PickerProps,
    /// A single click picks and finishes a field.
    pub quick_select: bool,
    /// Whether the keyboard may be reset by what is saved.
    pub unlocked: bool,
    /// A keyboard from a file: its Tap Dance dialog has no favorites.
    pub dummy: bool,
    /// The column of the entry's favorites.
    pub favorites: Option<AnyView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryDialogEvent {
    Save { index: usize, entry: Entry },
    UnlockRequired,
    Close,
    Changed,
}

/// The prefix of the ids of a kind's dialog.
pub(super) fn prefix(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Combo => "combo",
        EntryKind::KeyOverride => "ko",
        EntryKind::AltRepeatKey => "ar",
        EntryKind::TapDance | EntryKind::Macro => "td",
    }
}

pub(super) fn title_key(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Combo => "editor.combo.editTitle",
        EntryKind::KeyOverride => "editor.keyOverride.editTitle",
        EntryKind::AltRepeatKey => "editor.altRepeatKey.editTitle",
        EntryKind::TapDance | EntryKind::Macro => "editor.tapDance.editTitle",
    }
}

/// The picker of a dialog: the keycodes to choose from and nothing that acts
/// on the keymap.
pub(in crate::editors) fn dialog_picker(picker: &PickerProps) -> PickerProps {
    let mut props = picker.clone();
    props.view_selectable = false;
    props.show_hint = false;
    props.multi_select = false;
    props.selecting = false;
    props.selected = Default::default();
    props.highlighted = Default::default();
    props.tab_order = None;
    props.reorderable = false;
    props.keyboard_tab = None;
    props.footers = Default::default();
    // Tap dances and macros are picked from their tiles; the other entries are
    // not opened from inside a dialog.
    props.entries.combo = None;
    props.entries.key_override = None;
    props.entries.alt_repeat_key = None;
    props
}
