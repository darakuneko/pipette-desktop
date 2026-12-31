// SPDX-License-Identifier: GPL-2.0-or-later
//! "Apply to keymap" of a Key Label: which keymap tab is shown, the dialog
//! and the rewrite itself (`use-keymap-pack-tabs.ts`, `useKeymapApplyPrompt.ts`
//! and `use-keymap-rewrite.ts`).

use gpui_kit::Context;
use pipette_session::{Finished, KeymapApplyPrompt, PendingApply};

use super::EditorModel;
use crate::picker::pack_state::{PackTab, PackTabState, shows_pack_tabs};
use crate::state::labels::{LabelPack, QWERTY_LAYOUT};

#[derive(Default)]
pub(super) struct PackKeymap {
    tabs: PackTabState,
    prompt: KeymapApplyPrompt,
    /// The pack shown can rewrite the keymap there is.
    shown: bool,
    /// The name of the pack shown.
    name: String,
}

impl PackKeymap {
    /// Forgets what belonged to another keyboard.
    pub(super) fn reset(&mut self) {
        self.tabs.reset();
        self.prompt.layout_picked();
        self.shown = false;
    }
}

impl EditorModel {
    /// Takes the layout in effect and its pack as they are now. The keymap
    /// pane calls this whenever either may have changed.
    pub(crate) fn follow_pack(&mut self, layout: &str, pack: Option<&LabelPack>, cx: &mut Context<Self>) {
        let snapshot = self.session.read(cx).snapshot();
        let loaded = snapshot.keyboard.as_ref().is_some_and(|k| !k.data.keymap.is_empty());
        let restore_seq = snapshot.restore_seq;
        let table = pack.and_then(LabelPack::writable);
        let state = &mut self.keymap_pack;
        let before = (state.shown, state.tabs.tab(), state.prompt.pending().is_some());
        state.shown = shows_pack_tabs(table.is_some(), loaded, false);
        state.name = pack.map(|p| p.name.clone()).unwrap_or_default();
        state.prompt.observe(layout, table, restore_seq);
        let picked = state.tabs.layout_changed(layout);
        if before != (state.shown, state.tabs.tab(), state.prompt.pending().is_some()) {
            cx.notify();
        }
        if picked {
            self.deselect(cx);
        }
    }

    /// The user's own pick in the footer's layout select.
    pub fn pick_layout(&mut self, id: &str, cx: &mut Context<Self>) {
        let state = &mut self.keymap_pack;
        state.prompt.layout_picked();
        if state.tabs.user_picked(id, state.shown) {
            self.deselect(cx);
        }
        self.set_keyboard_layout(id, cx);
        cx.notify();
    }

    /// The tab shown, when the tabs are.
    pub fn pack_tab(&self) -> Option<PackTab> {
        self.keymap_pack.shown.then(|| self.keymap_pack.tabs.tab())
    }

    /// Whether the keymap on screen is a pack's simulation, which takes no
    /// edit.
    pub fn pack_read_only(&self) -> bool {
        self.keymap_pack.tabs.read_only(self.keymap_pack.shown)
    }

    /// The name of the pack the tabs are for.
    pub fn pack_name(&self) -> &str {
        &self.keymap_pack.name
    }

    pub fn select_pack_tab(&mut self, tab: PackTab, cx: &mut Context<Self>) {
        if self.keymap_pack.tabs.select(tab) {
            self.deselect(cx);
        }
        cx.notify();
    }

    /// Back to the keyboard's own keymap, as the editor shows it anew.
    pub(crate) fn reset_pack_tab(&mut self, cx: &mut Context<Self>) {
        self.keymap_pack.tabs.reset();
        cx.notify();
    }

    /// What the confirm dialog asks about.
    pub fn pending_apply(&self) -> Option<&PendingApply> {
        self.keymap_pack.prompt.pending()
    }

    /// A rewrite is being written.
    pub fn applying(&self) -> bool {
        self.keymap_pack.prompt.is_applying()
    }

    /// The last rewrite landed only in part.
    pub fn apply_failed(&self) -> bool {
        self.keymap_pack.prompt.error().is_some()
    }

    /// The simulation tab's Apply button.
    pub fn request_apply(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.keymap_pack;
        let name = state.name.clone();
        state.prompt.request(state.shown, Some(&name));
        cx.notify();
    }

    pub fn cancel_apply(&mut self, cx: &mut Context<Self>) {
        self.keymap_pack.prompt.cancel();
        cx.notify();
    }

    /// Writes the rewrite the dialog asks about. A rewrite that lands whole
    /// selects QWERTY, whose legends are then what the keys type.
    pub fn confirm_apply(&mut self, cx: &mut Context<Self>) {
        if self.keymap_pack.prompt.pending().is_none() || !self.start_copy(cx) {
            return;
        }
        let Some(confirmed) = self.keymap_pack.prompt.confirm() else {
            self.copying = false;
            return;
        };
        let ticket = self.session.read(cx).commands().rewrite_keymap(confirmed.table.clone());
        self.run(ticket, cx, move |this, result, cx| {
            this.copying = false;
            let error = match result {
                Ok(result) => {
                    Self::log_batch("rewrite", &result);
                    let error = result.error.as_ref().map(ToString::to_string);
                    // A keymap left mixed is not "what changed".
                    if error.is_none() {
                        this.flash_changes(&result, cx);
                    }
                    error
                }
                Err(closed) => Some(closed.to_string()),
            };
            if this.keymap_pack.prompt.finish(&confirmed, error) == Finished::SelectQwerty {
                this.set_keyboard_layout(QWERTY_LAYOUT, cx);
            }
            cx.notify();
        });
    }
}
