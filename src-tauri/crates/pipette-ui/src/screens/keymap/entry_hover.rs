// SPDX-License-Identifier: GPL-2.0-or-later
//! The bubble of a macro or tap dance key on the keymap
//! (`use-keymap-entry-hover.ts`): the pointer staying on such a key shows the
//! whole entry. It reads the key's own keycode, never a previewed or relabeled
//! legend.

use std::sync::Arc;

use gpui_kit::{Bounds, Context, Pixels, Window};
use pipette_keycodes::{get_tap_dance_index, is_tap_dance_keycode};
use pipette_session::Snapshot;

use super::KeymapPane;
use crate::keyboard::Slot;
use crate::picker::EntrySource;
use crate::picker::entries::EntryKind;
use crate::state::{app_state, session_slot};

impl KeymapPane {
    /// Gives the bubble the keyboard's entries and the setting.
    pub(super) fn follow_entry_bubble(&mut self, snapshot: &Snapshot, cx: &mut Context<Self>) {
        let (Some(keyboard), Some(mode)) = (&snapshot.keyboard, snapshot.connection.mode()) else { return };
        let source = EntrySource {
            table: Arc::new(keyboard.table.clone()),
            entries: super::picker_props::entries(keyboard, mode),
            enabled: app_state(cx).editor.read(cx).settings(cx).is_some_and(|s| s.prefs.entry_hover_preview),
        };
        self.entry_bubble.update(cx, |bubble, cx| bubble.set_source(source, cx));
    }

    /// The macro or tap dance the keycode of `slot` plays.
    fn entry_of(&self, slot: Slot, cx: &Context<Self>) -> Option<(EntryKind, usize)> {
        let state = app_state(cx);
        let keyboard = state.session.read(cx).snapshot().keyboard.clone()?;
        let layer = state.editor.read(cx).layer();
        let code = keyboard.keycode_of(layer, session_slot(slot)?)?;
        if is_tap_dance_keycode(code) {
            let index = usize::try_from(get_tap_dance_index(code)).ok()?;
            return Some((EntryKind::TapDance, index));
        }
        keyboard.table.macro_index(code).map(|index| (EntryKind::Macro, index as usize))
    }

    pub(super) fn hover_entry(
        &mut self,
        slot: Slot,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = app_state(cx).editor.read(cx);
        let blocked = editor.popover().is_some()
            || editor.has_picked()
            || editor.multi().next().is_some()
            || self.board.read(cx).dragging().is_some()
            || self.view_matrix.is_some();
        match self.entry_of(slot, cx).filter(|_| !blocked) {
            Some((kind, index)) => {
                self.entry_bubble.update(cx, |bubble, cx| bubble.show(kind, index, bounds, window, cx));
            }
            None => self.hide_entry(cx),
        }
    }

    pub(super) fn hide_entry(&mut self, cx: &mut Context<Self>) {
        self.entry_bubble.update(cx, |bubble, cx| bubble.hide(cx));
    }
}
