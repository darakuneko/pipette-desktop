// SPDX-License-Identifier: GPL-2.0-or-later
//! The key popover's place in the editor: the key it edits and the writes it
//! asks for (`useKeymapSelectionHandlers.ts`,
//! `use-keymap-history-actions.ts`). Any other change of the selection closes
//! it, and a write that lands after that leaves the selection alone.

use gpui_kit::Context;
use pipette_keycodes::{build_mod_mask_keycode, extract_basic_key};
use pipette_layout::MatrixPos;
use pipette_session::{
    Entry, HistoryView, MaskPart, PopoverStep, Slot, Step, after_popover_confirm, resolve_keycode,
};

use super::{EditorModel, Selected};

/// The key or encoder direction a popover is open on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopoverTarget {
    pub slot: Slot,
    /// It was opened on the inner rectangle of a tap/hold key.
    pub mask_clicked: bool,
    /// Tells one opening from another: each gets a popover of its own.
    pub serial: u64,
}

/// The undo step that changed only the popover's key: its id and the keycode
/// it puts back.
pub type HistoryStep = Option<(u64, i64)>;

impl EditorModel {
    pub fn popover(&self) -> Option<PopoverTarget> {
        self.popover
    }

    /// Whether a keymap write would be dropped now.
    pub fn writes_blocked(&self) -> bool {
        self.copying
    }

    /// Selects a key or encoder direction and opens the popover on it.
    pub fn open_popover(&mut self, slot: Slot, inner: bool, cx: &mut Context<Self>) {
        self.select(Some(Selected { slot, mask_part: inner }));
        self.popover = Some(self.new_target(slot, inner));
        cx.notify();
    }

    pub fn close_popover(&mut self, cx: &mut Context<Self>) {
        if self.drop_popover() {
            cx.notify();
        }
    }

    pub(super) fn drop_popover(&mut self) -> bool {
        let open = self.popover.take().is_some();
        if open {
            self.epoch += 1;
        }
        open
    }

    fn new_target(&mut self, slot: Slot, mask_clicked: bool) -> PopoverTarget {
        self.popovers += 1;
        PopoverTarget { slot, mask_clicked, serial: self.popovers }
    }

    /// The keycode under the popover, and whether its inner part is edited.
    fn popover_code(&self, cx: &Context<Self>) -> Option<(i64, bool)> {
        let target = self.popover?;
        let keyboard = self.keyboard(cx)?;
        let current = keyboard.keycode_of(self.layer, target.slot).unwrap_or(0);
        let table = &keyboard.table;
        let inner = target.mask_clicked && table.is_mask(&table.serialize(current));
        Some((current, inner))
    }

    /// A keycode picked in the popover. With `takes_inner` it is a masked
    /// keycode still waiting for its inner key.
    pub fn popover_pick(&mut self, picked: u16, takes_inner: bool, cx: &mut Context<Self>) {
        let (Some((current, inner)), Some(keyboard)) = (self.popover_code(cx), self.keyboard(cx)) else {
            return;
        };
        let code = resolve_keycode(&keyboard.table, current, i64::from(picked), inner);
        self.popover_write(code, inner.then_some(MaskPart::Inner), Some(!inner && takes_inner), cx);
    }

    /// A keycode number from the popover: `advance` for a choice, not set
    /// while the wrapper alone is being set up.
    pub fn popover_raw(&mut self, code: i64, advance: bool, cx: &mut Context<Self>) {
        self.popover_write(code, None, Some(!advance), cx);
    }

    /// New modifiers for the popover's mod mask: the popover stays.
    pub fn popover_mod_mask(&mut self, mask: i64, cx: &mut Context<Self>) {
        let Some((current, _)) = self.popover_code(cx) else { return };
        let code = build_mod_mask_keycode(mask, extract_basic_key(current));
        self.popover_write(code, Some(MaskPart::Outer), None, cx);
    }

    /// Writes onto the popover's key. `confirm` is `Some(stay_open)` for a
    /// choice, after which the popover stays, moves on or closes.
    fn popover_write(
        &mut self,
        code: i64,
        mask_part: Option<MaskPart>,
        confirm: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let (Some(target), Ok(code)) = (self.popover, u16::try_from(code)) else { return };
        if self.copying {
            return;
        }
        if confirm.is_some() {
            self.epoch += 1;
        }
        let epoch = self.epoch;
        let walk = self.walk(cx);
        let auto_advance = self.auto_advance(cx);
        self.single_writes += 1;
        let ticket = self.session.read(cx).commands().set_keycode(self.layer, target.slot, code, mask_part);
        self.run(ticket, cx, move |this, result, cx| {
            this.single_writes -= 1;
            match result {
                Ok(Ok(())) => {}
                Ok(Err(err)) => return log::error!("The keycode could not be written: {err}"),
                Err(err) => return log::error!("The keycode could not be written: {err}"),
            }
            let Some(stay_open) = confirm.filter(|_| this.epoch == epoch) else { return };
            let from = match target.slot {
                Slot::Key { row, col } => Some(MatrixPos::new(row.into(), col.into())),
                Slot::Encoder { .. } => None,
            };
            match after_popover_confirm(&walk, from, auto_advance, stay_open, |_| true) {
                PopoverStep::Keep => return,
                PopoverStep::MoveTo(next) => {
                    let (Ok(row), Ok(col)) = (u8::try_from(next.row), u8::try_from(next.col)) else { return };
                    let slot = Slot::Key { row, col };
                    this.select(Some(Selected { slot, mask_part: false }));
                    this.popover = Some(this.new_target(slot, false));
                }
                PopoverStep::Close => {
                    this.drop_popover();
                }
            }
            cx.notify();
        });
        cx.notify();
    }

    /// The undo and redo steps the popover offers: the top ones, when they
    /// changed its key alone.
    pub fn popover_history(&self, history: &HistoryView) -> (HistoryStep, HistoryStep) {
        let Some(target) = self.popover else { return (None, None) };
        let own = |entry: &Entry| match &entry.step {
            Step::Single(change) if change.layer == self.layer && change.slot == target.slot => Some(*change),
            _ => None,
        };
        (
            history.undo.as_deref().and_then(|e| own(e).map(|change| (e.id, change.old))),
            history.redo.as_deref().and_then(|e| own(e).map(|change| (e.id, change.new))),
        )
    }

    /// The popover's Undo: the popover closes once it is done.
    pub fn popover_undo(&mut self, cx: &mut Context<Self>) {
        let Some((id, _)) = self.popover_history(&self.snapshot(cx).history).0 else { return };
        if !self.start_copy(cx) {
            return;
        }
        let ticket = self.session.read(cx).commands().undo(Some(id));
        self.history_step("undo", ticket, Some(self.epoch), cx);
    }

    pub fn popover_redo(&mut self, cx: &mut Context<Self>) {
        let Some((id, _)) = self.popover_history(&self.snapshot(cx).history).1 else { return };
        if !self.start_copy(cx) {
            return;
        }
        let ticket = self.session.read(cx).commands().redo(Some(id));
        self.history_step("redo", ticket, Some(self.epoch), cx);
    }
}
