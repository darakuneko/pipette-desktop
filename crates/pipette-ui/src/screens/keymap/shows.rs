// SPDX-License-Identifier: GPL-2.0-or-later
//! What the keymap views show of the session, so that a snapshot that changes
//! none of it (a keystroke of a recording) redraws nothing.

use std::sync::Arc;

use pipette_session::{Keyboard, KeyboardSettings, Mode, Snapshot};

#[derive(Clone, Default)]
pub(super) struct Shows {
    keyboard: Option<Arc<Keyboard>>,
    settings: Option<Arc<KeyboardSettings>>,
    generation: u64,
    mode: Option<Mode>,
    undo: Option<u64>,
    redo: Option<u64>,
}

fn same<T>(a: Option<&Arc<T>>, b: Option<&Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl Shows {
    pub(super) fn of(snapshot: &Snapshot) -> Self {
        Self {
            keyboard: snapshot.keyboard.clone(),
            settings: snapshot.settings.clone(),
            generation: snapshot.generation,
            mode: snapshot.connection.mode(),
            undo: snapshot.history.undo.as_ref().map(|entry| entry.id),
            redo: snapshot.history.redo.as_ref().map(|entry| entry.id),
        }
    }
}

impl PartialEq for Shows {
    fn eq(&self, other: &Self) -> bool {
        same(self.keyboard.as_ref(), other.keyboard.as_ref())
            && same(self.settings.as_ref(), other.settings.as_ref())
            && self.generation == other.generation
            && self.mode == other.mode
            && self.undo == other.undo
            && self.redo == other.redo
    }
}
