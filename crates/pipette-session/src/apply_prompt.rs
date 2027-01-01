// SPDX-License-Identifier: GPL-2.0-or-later
//! Whether a Key Label layout's "apply to keymap" may be confirmed, and what
//! happens to the layout selection afterwards (`useKeymapApplyPrompt.ts`).

use pipette_keycodes::KeymapRewriteTable;

/// The layout whose names are the keycodes' own.
pub const QWERTY_LAYOUT_ID: &str = "qwerty";

/// What the confirm dialog is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingApply {
    pub id: String,
    pub name: String,
    pub table: KeymapRewriteTable,
}

/// A confirmed rewrite, to be handed back with its result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmed {
    pub table: KeymapRewriteTable,
    request_seq: u64,
    restore_seq: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finished {
    /// Select QWERTY: the keymap now types what the layout showed.
    SelectQwerty,
    /// Leave the selection as it is.
    Keep,
}

#[derive(Debug, Default)]
pub struct KeymapApplyPrompt {
    pending: Option<PendingApply>,
    error: Option<String>,
    in_flight: bool,
    request_seq: u64,
    layout: String,
    table: Option<KeymapRewriteTable>,
    restore_seq: u64,
}

impl KeymapApplyPrompt {
    pub fn new(layout: &str, table: Option<KeymapRewriteTable>, restore_seq: u64) -> Self {
        Self { layout: layout.to_owned(), table, restore_seq, ..Self::default() }
    }

    pub fn pending(&self) -> Option<&PendingApply> {
        self.pending.as_ref()
    }

    /// The error of a rewrite that landed only in part.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn is_applying(&self) -> bool {
        self.in_flight
    }

    fn supersede(&mut self) {
        self.request_seq += 1;
        self.pending = None;
    }

    /// Takes the selected layout, its rewrite table and the restore counter
    /// as they are now; a change of any of them closes the dialog.
    pub fn observe(&mut self, layout: &str, table: Option<&KeymapRewriteTable>, restore_seq: u64) {
        if self.layout != layout {
            self.layout = layout.to_owned();
            self.supersede();
        }
        if self.table.as_ref() != table {
            self.table = table.cloned();
            self.supersede();
        }
        if self.restore_seq != restore_seq {
            self.restore_seq = restore_seq;
            self.pending = None;
        }
    }

    /// The user picked a layout in the selector (also the one shown).
    pub fn layout_picked(&mut self) {
        self.error = None;
        self.supersede();
    }

    /// The Apply button: opens the dialog when the selected layout can
    /// rewrite a keymap that is there.
    pub fn request(&mut self, keymap_editable: bool, layout_name: Option<&str>) {
        self.error = None;
        if self.layout == QWERTY_LAYOUT_ID || !keymap_editable {
            return;
        }
        let Some(table) = self.table.clone() else { return };
        self.request_seq += 1;
        self.pending = Some(PendingApply {
            id: self.layout.clone(),
            name: layout_name.unwrap_or(&self.layout).to_owned(),
            table,
        });
    }

    /// Nothing while a rewrite runs.
    pub fn cancel(&mut self) {
        if !self.in_flight {
            self.pending = None;
        }
    }

    /// The rewrite to run, once.
    pub fn confirm(&mut self) -> Option<Confirmed> {
        if self.in_flight {
            return None;
        }
        let table = self.pending.as_ref()?.table.clone();
        self.in_flight = true;
        Some(Confirmed { table, request_seq: self.request_seq, restore_seq: self.restore_seq })
    }

    /// Takes the rewrite's result. One superseded by another layout or a
    /// restore meanwhile is dropped.
    pub fn finish(&mut self, confirmed: &Confirmed, error: Option<String>) -> Finished {
        self.in_flight = false;
        self.pending = None;
        if confirmed.request_seq != self.request_seq || confirmed.restore_seq != self.restore_seq {
            return Finished::Keep;
        }
        match error {
            Some(error) => {
                self.error = Some(error);
                Finished::Keep
            }
            None => Finished::SelectQwerty,
        }
    }
}
