// SPDX-License-Identifier: GPL-2.0-or-later
//! The keycode fields of an entry editor with their picker and popover, as
//! the Tap Dance, Combo, Key Override and Alt Repeat Key dialogs share them
//! (KeycodeEntryModalShell.tsx, useKeycodeEntryModal.ts).
//!
//! The dialog keeps the entry, gives the editor the values and writes what
//! [`FieldEditorEvent::Changed`] says. While a field is selected, only that
//! field and the picker are shown, and the dialog hides its title, footer and
//! other controls.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, ElementId, Entity, EventEmitter, IntoElement, Render, SharedString, Subscription,
    TestSupportExt as _, Window, div,
};

use super::field::{FieldEvent, FieldProps, KeycodeField};
use super::key_popover::{KeyPopover, KeyPopoverProps, PopoverEvent};
use super::masked::{MaskPart, MaskedSelection, MaskedUpdate};
use super::popover_model::PopoverSettings;
use super::view::{Picker, PickerEvent, PickerProps};
use crate::components::child_id;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// One field of the entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub label: SharedString,
    pub value: i64,
}

#[derive(Clone)]
pub struct FieldEditorProps {
    /// Which entry the fields belong to. Another one starts afresh: nothing
    /// stays selected or open, and nothing of the last entry is written.
    pub entry: SharedString,
    pub fields: Vec<Field>,
    /// The picker's settings; the editor sets what a masked pick needs.
    pub picker: PickerProps,
    /// A single click picks and finishes a field.
    pub quick_select: bool,
    /// The height of the picker in design pixels.
    pub picker_height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldEditorEvent {
    /// Field `field` now holds `code`.
    Changed { field: usize, code: i64 },
    /// A field was selected or left.
    SelectionChanged(Option<usize>),
}

/// The field being picked into.
struct Editing {
    field: usize,
    /// What the field held before, which closing the picker puts back.
    before: i64,
    masked: MaskedSelection,
}

struct Popup {
    field: usize,
    view: Entity<KeyPopover>,
    _events: Subscription,
}

pub struct FieldEditor {
    id: ElementId,
    props: FieldEditorProps,
    fields: Vec<(Entity<KeycodeField>, Subscription)>,
    editing: Option<Editing>,
    picker: Option<(Entity<Picker>, Subscription)>,
    popover: Option<Popup>,
    /// Numbers the popovers, so that each one starts afresh.
    popovers: usize,
}

impl EventEmitter<FieldEditorEvent> for FieldEditor {}

impl FieldEditor {
    pub fn new(
        id: impl Into<ElementId>,
        props: FieldEditorProps,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut editor = Self {
            id: id.into(),
            props,
            fields: Vec::new(),
            editing: None,
            picker: None,
            popover: None,
            popovers: 0,
        };
        editor.sync(window, cx);
        editor
    }

    /// Takes the values and settings in effect.
    pub fn set_props(&mut self, props: FieldEditorProps, window: &mut Window, cx: &mut Context<Self>) {
        let other = props.entry != self.props.entry;
        self.props = props;
        if other || self.editing.as_ref().is_some_and(|editing| editing.field >= self.props.fields.len()) {
            self.leave(cx);
        }
        if other {
            self.fields.clear();
        }
        self.sync(window, cx);
    }

    /// The selected field.
    pub fn selected(&self) -> Option<usize> {
        self.editing.as_ref().map(|editing| editing.field)
    }

    pub fn picker(&self) -> Option<&Entity<Picker>> {
        self.picker.as_ref().map(|(picker, _)| picker)
    }

    pub fn popover(&self) -> Option<&Entity<KeyPopover>> {
        self.popover.as_ref().map(|popup| &popup.view)
    }

    pub fn field(&self, index: usize) -> Option<&Entity<KeycodeField>> {
        self.fields.get(index).map(|(field, _)| field)
    }

    /// Escape, or the picker's close button: the selected field gets its
    /// value back. Answers whether a field was selected.
    pub fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(editing) = &self.editing else { return false };
        let (field, before) = (editing.field, editing.before);
        self.write(field, before, cx);
        self.leave(cx);
        self.sync(window, cx);
        true
    }

    fn field_props(&self, index: usize) -> FieldProps {
        let field = &self.props.fields[index];
        let selected = self.editing.as_ref().filter(|editing| editing.field == index);
        let mut props = FieldProps::new(self.props.picker.table.clone(), field.value, field.label.clone());
        props.selected = selected.is_some();
        props.selected_mask_part =
            selected.is_some_and(|editing| editing.masked.part() == Some(MaskPart::Inner));
        props.mask_parts = true;
        props.double_click = self.editing.is_some();
        props
    }

    fn picker_props(&self) -> PickerProps {
        let mut props = self.props.picker.clone();
        props.closable = true;
        if let Some(editing) = &self.editing {
            props.mask_only = editing.masked.mask_only(&props.table);
            props.lm_mode = editing.masked.lm_mode(&props.table);
        }
        props
    }

    /// Brings the field views and the picker in line with the state.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fields.truncate(self.props.fields.len());
        for index in 0..self.props.fields.len() {
            let props = self.field_props(index);
            match self.fields.get(index) {
                Some((field, _)) => field.update(cx, |field, cx| field.set_props(props, window, cx)),
                None => {
                    let id = child_id(&self.id, format!("field-{index}"));
                    let field = cx.new(|cx| KeycodeField::new(id, props, window, cx));
                    let events = cx.subscribe_in(&field, window, move |this, _, event, window, cx| {
                        this.on_field(index, *event, window, cx);
                    });
                    self.fields.push((field, events));
                }
            }
        }
        if self.editing.is_some() {
            let props = self.picker_props();
            match &self.picker {
                Some((picker, _)) => picker.update(cx, |picker, cx| picker.set_props(props, cx)),
                None => {
                    let id = child_id(&self.id, "picker");
                    let picker = cx.new(|cx| Picker::new(id, props, window, cx));
                    let events = cx.subscribe_in(&picker, window, |this, _, event, window, cx| {
                        this.on_picker(event, window, cx);
                    });
                    self.picker = Some((picker, events));
                }
            }
        }
        if let Some(popup) = &self.popover {
            let current = self.props.fields.get(popup.field).map(|field| field.value);
            let table = self.props.picker.table.clone();
            popup.view.update(cx, |popover, cx| {
                if let Some(current) = current {
                    let mut props = popover.props().clone();
                    props.current = current;
                    props.table = table;
                    popover.set_props(props, cx);
                }
            });
        }
        cx.notify();
    }

    fn write(&mut self, field: usize, code: i64, cx: &mut Context<Self>) {
        if let Some(entry) = self.props.fields.get_mut(field)
            && entry.value != code
        {
            entry.value = code;
            cx.emit(FieldEditorEvent::Changed { field, code });
        }
    }

    fn edit(&mut self, field: usize, masked: Option<MaskPart>, cx: &mut Context<Self>) {
        let value = self.props.fields[field].value;
        let table = &self.props.picker.table;
        let masked = match masked {
            Some(part) => MaskedSelection::editing(value, part),
            None => MaskedSelection::for_field(table, Some(value)),
        };
        self.editing = Some(Editing { field, before: value, masked });
        cx.emit(FieldEditorEvent::SelectionChanged(Some(field)));
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.popover = None;
        self.picker = None;
        if self.editing.take().is_some() {
            cx.emit(FieldEditorEvent::SelectionChanged(None));
        }
    }

    fn on_field(&mut self, index: usize, event: FieldEvent, window: &mut Window, cx: &mut Context<Self>) {
        match (event, &mut self.editing) {
            (FieldEvent::Select, None) => self.edit(index, None, cx),
            (FieldEvent::MaskPart(part), None) => self.edit(index, Some(part), cx),
            (FieldEvent::MaskPart(part), Some(editing)) if editing.field == index => {
                editing.masked.set_part(part);
            }
            (FieldEvent::DoubleClick { bounds }, Some(_)) => {
                let table = self.props.picker.table.clone();
                let current = self.props.fields[index].value;
                let mut props = KeyPopoverProps::new(table, bounds, current);
                props.settings =
                    PopoverSettings { quick_select: self.props.quick_select, ..PopoverSettings::default() };
                self.popovers += 1;
                let id = child_id(&self.id, format!("popover-{}", self.popovers));
                let view = cx.new(|cx| KeyPopover::new(id, props, window, cx));
                let events = cx.subscribe_in(&view, window, |this, _, event, window, cx| {
                    this.on_popover(event, window, cx);
                });
                self.popover = Some(Popup { field: index, view, _events: events });
            }
            _ => return,
        }
        self.sync(window, cx);
    }

    fn apply(&mut self, update: MaskedUpdate, cx: &mut Context<Self>) {
        let Some(field) = self.selected() else { return };
        self.write(field, update.code, cx);
        if update.commit {
            self.leave(cx);
        }
    }

    fn on_picker(&mut self, event: &PickerEvent, window: &mut Window, cx: &mut Context<Self>) {
        let table = self.props.picker.table.clone();
        let quick_select = self.props.quick_select;
        let Some(editing) = &mut self.editing else { return };
        match event {
            PickerEvent::Picked(keycode) => {
                let update = editing.masked.click(&table, keycode, quick_select);
                self.apply(update, cx);
            }
            PickerEvent::DoublePicked(keycode) if !quick_select => {
                let update = editing.masked.double_click(&table, keycode);
                self.apply(update, cx);
            }
            PickerEvent::Confirm => self.leave(cx),
            PickerEvent::Close => {
                self.cancel(window, cx);
                return;
            }
            _ => return,
        }
        self.sync(window, cx);
    }

    fn on_popover(&mut self, event: &PopoverEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.popover.as_ref().map(|popup| popup.field) else { return };
        match event {
            PopoverEvent::Select(keycode) => {
                let code = self.props.picker.table.deserialize(&keycode.qmk_id);
                self.write(field, code, cx);
            }
            PopoverEvent::Raw { code, .. } => self.write(field, *code, cx),
            PopoverEvent::Confirm => self.leave(cx),
            PopoverEvent::Close => self.popover = None,
            _ => return,
        }
        self.sync(window, cx);
    }
}

impl Render for FieldEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let selected = self.selected();
        let hint = !self.props.quick_select
            && self.popover.is_none()
            && self.editing.as_ref().is_some_and(|editing| {
                self.props.fields.get(editing.field).is_some_and(|field| field.value != editing.before)
            });
        let rows: Vec<_> = self
            .props
            .fields
            .iter()
            .zip(&self.fields)
            .enumerate()
            .filter(|(index, _)| selected.is_none_or(|selected| selected == *index))
            .map(|(index, (field, (view, _)))| {
                div()
                    .flex()
                    .items_center()
                    .gap(space(3.))
                    .child(
                        div()
                            .min_w(rem(140.))
                            .text_size(TEXT_SM)
                            .line_height(LINE_SM)
                            .text_color(palette.content)
                            .child(field.label.clone()),
                    )
                    .child(view.clone())
                    .children((hint && selected == Some(index)).then(|| {
                        div()
                            .text_size(TEXT_XS)
                            .line_height(LINE_XS)
                            .text_color(palette.content_muted)
                            .child(cx.t("editor.keymap.pickerDoubleClickHint"))
                    }))
            })
            .collect();
        div()
            .id(self.id.clone())
            .test_support()
            .flex()
            .flex_col()
            .gap(space(2.))
            .children(rows)
            .children(self.picker.as_ref().map(|(picker, _)| {
                // The picker fills the room it is given.
                div().mt(space(1.)).h(rem(self.props.picker_height)).child(picker.clone())
            }))
            .children(self.popover.as_ref().map(|popup| popup.view.clone()))
    }
}
