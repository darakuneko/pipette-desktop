// SPDX-License-Identifier: GPL-2.0-or-later
//! The key popover over the keymap (`keymap-editor-popover.tsx`): one for each
//! opening, given the key's keycode as it is written, and its events passed to
//! the editor.

use std::sync::Arc;

use gpui_kit::{AppContext as _, Bounds, Context, Entity, Pixels, Subscription, Window};
use pipette_keycodes::KeycodeTable;
use pipette_session::Snapshot;

use super::KeymapPane;
use crate::picker::popover_model::PopoverSettings;
use crate::picker::{KeyPopover, KeyPopoverProps, PopoverEvent};
use crate::state::{LabelPack, app_state};

pub(super) struct Popup {
    serial: u64,
    view: Entity<KeyPopover>,
    table: Arc<KeycodeTable>,
    given: Given,
    _subscription: Subscription,
}

impl Popup {
    pub(super) fn view(&self) -> &Entity<KeyPopover> {
        &self.view
    }
}

/// What the popover's data depends on.
#[derive(Clone, PartialEq)]
struct Given {
    current: i64,
    layers: u32,
    layer: u8,
    layer_names: Arc<Vec<String>>,
    mask_only: bool,
    quick_select: bool,
    writes_blocked: bool,
    previous: Option<i64>,
    next: Option<i64>,
    labels: (String, u64),
}

impl Given {
    fn props(
        &self,
        table: Arc<KeycodeTable>,
        anchor: Bounds<Pixels>,
        pack: Option<&LabelPack>,
    ) -> KeyPopoverProps {
        let mut props = KeyPopoverProps::new(table, anchor, self.current);
        props.layers = self.layers;
        props.current_layer = Some(u32::from(self.layer));
        props.layer_names = self.layer_names.clone();
        props.settings = PopoverSettings {
            mask_only: self.mask_only,
            quick_select: self.quick_select,
            close_on_select: false,
            takes_mod_mask: true,
            writes_blocked: self.writes_blocked,
            ..PopoverSettings::default()
        };
        props.previous = self.previous;
        props.next = self.next;
        props.labels = pack.map(|pack| Arc::new(pack.labels.clone()));
        props
    }
}

impl KeymapPane {
    /// Brings the popover in line with the editor's: opens one, moves it on,
    /// gives it what changed, or drops it.
    pub(super) fn follow_popup(
        &mut self,
        snapshot: &Snapshot,
        layout: &str,
        pack: Option<&LabelPack>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = app_state(cx);
        let (editor, labels, config) = (state.editor.clone(), state.labels.clone(), state.config.clone());
        let edited = editor.read(cx);
        let (Some(target), Some(keyboard)) = (edited.popover(), &snapshot.keyboard) else {
            if self.popup.take().is_some() {
                cx.notify();
            }
            return;
        };
        let layer = edited.layer();
        let current = keyboard.keycode_of(layer, target.slot).unwrap_or(0);
        let (previous, next) = edited.popover_history(&snapshot.history);
        let open = self.popup.as_ref().filter(|popup| popup.serial == target.serial);
        let table = open.map_or_else(|| Arc::new(keyboard.table.clone()), |popup| popup.table.clone());
        let given = Given {
            current,
            layers: keyboard.layers(),
            layer,
            layer_names: Arc::new(keyboard.layer_names()),
            mask_only: target.mask_clicked && table.is_mask(&table.serialize(current)),
            quick_select: snapshot
                .settings
                .as_ref()
                .map_or_else(|| config.read(cx).flag("defaultQuickSelect"), |s| s.prefs.quick_select),
            writes_blocked: edited.writes_blocked(),
            previous: previous.map(|(_, code)| code),
            next: next.map(|(_, code)| code),
            labels: (layout.to_owned(), labels.read(cx).revision()),
        };
        if let Some(popup) = self.popup.as_mut().filter(|popup| popup.serial == target.serial) {
            if popup.given != given {
                let anchor = popup.view.read(cx).props().anchor;
                let mut props = given.props(table, anchor, pack);
                // The same legends stay the same, so the search index is kept.
                if popup.given.labels == given.labels {
                    props.labels = popup.view.read(cx).props().labels.clone();
                }
                popup.view.update(cx, |view, cx| view.set_props(props, cx));
                popup.given = given;
            }
            return;
        }
        // Where the double click was made, or the key the walk moved on to.
        let drawn = crate::state::drawn_slot(target.slot);
        let anchor = self
            .popup_anchor
            .take()
            .filter(|(slot, _)| *slot == drawn)
            .map(|(_, bounds)| bounds)
            .or_else(|| self.board.read(cx).key_bounds(drawn));
        let Some(anchor) = anchor else {
            self.popup = None;
            editor.update(cx, |editor, cx| editor.close_popover(cx));
            return;
        };
        let props = given.props(table.clone(), anchor, pack);
        let id = ("key-popover", target.serial);
        let view = cx.new(|cx| KeyPopover::new(id, props, window, cx));
        let subscription = cx.subscribe(&view, |_, _, event: &PopoverEvent, cx| popover_event(event, cx));
        self.popup = Some(Popup { serial: target.serial, view, table, given, _subscription: subscription });
        cx.notify();
    }
}

fn popover_event(event: &PopoverEvent, cx: &mut Context<KeymapPane>) {
    let editor = app_state(cx).editor.clone();
    let table = app_state(cx).session.read(cx).snapshot().keyboard.clone();
    editor.update(cx, |editor, cx| match *event {
        PopoverEvent::Select(ref keycode) => {
            let Some(keyboard) = table else { return };
            let code = keyboard.table.deserialize(&keycode.qmk_id);
            if let Ok(code) = u16::try_from(code) {
                editor.popover_pick(code, keyboard.table.is_mask(&keycode.qmk_id), cx);
            }
        }
        PopoverEvent::Raw { code, advance } => editor.popover_raw(code, advance, cx),
        PopoverEvent::ModMask(mask) => editor.popover_mod_mask(mask, cx),
        PopoverEvent::Layer(layer) => {
            if let Ok(layer) = u8::try_from(layer) {
                editor.set_layer(layer, cx);
            }
        }
        PopoverEvent::Undo => editor.popover_undo(cx),
        PopoverEvent::Redo => editor.popover_redo(cx),
        // Only asked for by a popover that closes itself.
        PopoverEvent::Confirm => {}
        PopoverEvent::Close => editor.close_popover(cx),
    });
}
