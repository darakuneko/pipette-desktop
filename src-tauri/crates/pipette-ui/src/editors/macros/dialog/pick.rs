// SPDX-License-Identifier: GPL-2.0-or-later
//! The picker and the popover of the keycode being picked.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, IntoElement, Subscription, Window, div};
use pipette_keycodes::is_macro_keycode_number;

use super::MacroDialog;
use crate::components::child_id;
use crate::editors::dialog::props::dialog_picker;
use crate::editors::macros::session::Place;
use crate::metrics::{MODAL_HEIGHT_90VH, rem, space, to_pixels};
use crate::picker::popover_model::PopoverSettings;
use crate::picker::{KeyPopover, KeyPopoverProps, Picker, PickerEvent, PopoverEvent};

/// The height of the dialog around the picker while a keycode is picked.
const AROUND_PICKER: f32 = 220.;

#[derive(Default)]
pub(super) struct Picking {
    picker: Option<(Entity<Picker>, Subscription)>,
    popover: Option<(Place, Entity<KeyPopover>, Subscription)>,
    /// Numbers the popovers, so that each one starts afresh.
    popovers: usize,
    /// The picker's height in design pixels.
    height: f32,
}

impl MacroDialog {
    /// The picker of the keycode being picked.
    pub fn picker(&self) -> Option<&Entity<Picker>> {
        self.pick.picker.as_ref().map(|(picker, _)| picker)
    }

    pub fn popover(&self) -> Option<&Entity<KeyPopover>> {
        self.pick.popover.as_ref().map(|(_, popover, _)| popover)
    }

    pub(super) fn follow_window(&mut self, window: &Window, cx: &mut Context<Self>) {
        let area = crate::shell::content_bounds(window, cx);
        let height = area.size.height / to_pixels(1., window) * MODAL_HEIGHT_90VH;
        self.pick.height = (height - AROUND_PICKER).clamp(200., 494.);
    }

    pub(super) fn sync_pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.selected().is_none() {
            self.pick.picker = None;
            self.pick.popover = None;
            return;
        }
        let mut props = dialog_picker(&self.props.picker);
        props.closable = false;
        props.mask_only = self.editor.mask().mask_only(&props.table);
        props.lm_mode = self.editor.mask().lm_mode(&props.table);
        match &self.pick.picker {
            Some((picker, _)) => picker.update(cx, |picker, cx| picker.set_props(props, cx)),
            None => {
                let picker = cx.new(|cx| Picker::new("macro-picker", props, window, cx));
                let events = cx.subscribe_in(&picker, window, |this, _, event, window, cx| {
                    this.on_picker(event, window, cx);
                });
                self.pick.picker = Some((picker, events));
            }
        }
        self.sync_popover(window, cx);
    }

    fn sync_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = self.editor.popover() else {
            self.pick.popover = None;
            return;
        };
        let current = self.editor.code_at(place);
        if let Some((at, popover, _)) = &self.pick.popover
            && *at == place
        {
            popover.update(cx, |popover, cx| {
                let mut props = popover.props().clone();
                props.current = current;
                popover.set_props(props, cx);
            });
            return;
        }
        let table = self.props.picker.table.clone();
        let count =
            self.editor.actions().get(place.action).and_then(|a| a.keycodes()).map_or(0, <[i64]>::len);
        let protocol = self.props.vial_protocol;
        let mut props = KeyPopoverProps::new(table, self.anchor, current);
        props.layers = self.props.layers;
        props.labels = self.props.picker.labels.clone();
        props.settings = PopoverSettings {
            quick_select: self.props.quick_select,
            // The place after the last keycode has none to search for.
            empty_initial: place.key >= count,
            ..PopoverSettings::default()
        };
        props.raw_allowed = Some(Rc::new(move |code| is_macro_keycode_number(code, protocol)));
        self.pick.popovers += 1;
        let id = child_id(&"macro-modal".into(), format!("popover-{}", self.pick.popovers));
        let popover = cx.new(|cx| KeyPopover::new(id, props, window, cx));
        let events = cx.subscribe_in(&popover, window, |this, _, event, window, cx| {
            this.on_popover(event, window, cx);
        });
        self.pick.popover = Some((place, popover, events));
    }

    fn on_picker(&mut self, event: &PickerEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (quick, advance) = (self.props.quick_select, self.props.auto_advance);
        match event {
            PickerEvent::Picked(keycode) => self.editor.pick(keycode, quick, false, advance),
            PickerEvent::DoublePicked(keycode) if !quick => self.editor.pick(keycode, quick, true, advance),
            PickerEvent::Confirm if self.editor.has_pending_edit() => self.editor.commit_edit(),
            _ => return,
        }
        self.after_change(window, cx);
    }

    fn on_popover(&mut self, event: &PopoverEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PopoverEvent::Select(keycode) => {
                let code = self.props.picker.table.deserialize(&keycode.qmk_id);
                self.editor.apply(code);
            }
            PopoverEvent::Raw { code, .. } => self.editor.apply(*code),
            PopoverEvent::Confirm => self.editor.close_popover(true),
            PopoverEvent::Close => self.editor.close_popover(false),
            _ => return,
        }
        self.after_change(window, cx);
    }

    pub(super) fn picker_area(&self, _: &Window) -> Option<AnyElement> {
        let (picker, _) = self.pick.picker.as_ref()?;
        Some(
            div()
                .id("macro-picker-area")
                .flex_shrink_0()
                .px(space(6.))
                .pb(space(6.))
                // The picker's height, then the padding below it.
                .h(rem(self.pick.height + 24.))
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(picker.clone())
                .into_any_element(),
        )
    }

    pub(super) fn popover_view(&self) -> Option<Entity<KeyPopover>> {
        self.popover().cloned()
    }
}
