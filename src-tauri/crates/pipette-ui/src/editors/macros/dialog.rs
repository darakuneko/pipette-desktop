// SPDX-License-Identifier: GPL-2.0-or-later
//! The macro dialog (MacroModal.tsx, MacroEditor.tsx): the actions of one
//! macro, the memory all macros take, adding, recording and the text form, the
//! picker of a keycode, Clear, Revert and Save, and beside them the column of
//! the macro favorites.
//!
//! The owner keeps an `Entity<MacroDialog>` while the dialog is open, draws
//! it, gives it [`MacroDialogProps`] again whenever one of them changes, and
//! acts on [`MacroDialogEvent`]s. Open it on an unlocked keyboard: macros are
//! written to no other.
//!
//! - [`MacroDialogEvent::Save`]: write the buffer to the keyboard (a keyboard
//!   from a file keeps it in memory only). Once it is written, give the new
//!   buffer and drop the dialog; when writing fails, keep it.
//! - [`MacroDialogEvent::UnlockRequired`]: open the unlock dialog, then give
//!   `unlocked`: the dialog sends the Save that waited.
//! - [`MacroDialogEvent::Close`]: drop the dialog.
//! - [`MacroDialogEvent::Changed`]: the shown macro changed; the favorites
//!   column reads [`MacroDialog::editor`].
//!
//! When the keyboard goes away, or has no macro `index` any more, the owner
//! drops the dialog, which also ends a recording. A buffer changed from
//! outside is given as it is: macros with unsaved actions keep them.

use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, EventEmitter, FocusHandle, IntoElement, KeyDownEvent, Pixels, Render, Subscription,
    TestSupportExt as _, Window, div,
};

use super::draft::MacroSet;
use super::session::{MacroSaveStep, MacroSession};
use crate::components::{Modal, ModalHeight};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_XS, MODAL_2XL, MODAL_3XL, MODAL_HEIGHT_90VH, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

mod parts;
mod pick;
mod props;
mod record;
mod rows;
mod text_editor;

pub use props::{MacroDialogEvent, MacroDialogProps};

use record::Recording;
use rows::Row;
use text_editor::TextEditor;

/// The width of the favorites column (`w-macro-editor`).
const FAVORITES_WIDTH: f32 = 456.;

pub struct MacroDialog {
    props: MacroDialogProps,
    editor: MacroSession,
    rows: Vec<Row>,
    pick: pick::Picking,
    /// The bounds of the keycode the popover opens beside.
    anchor: Bounds<Pixels>,
    recording: Option<Recording>,
    text_editor: Option<TextEditor>,
    focus: FocusHandle,
    _activation: Subscription,
}

impl EventEmitter<MacroDialogEvent> for MacroDialog {}

fn session(props: &MacroDialogProps) -> MacroSession {
    let mut macros = MacroSet::new(&props.buffer, props.count, props.buffer_size, props.vial_protocol);
    if props.dummy {
        macros = macros.of_file();
    }
    MacroSession::new(props.picker.table.clone(), macros, props.vial_protocol, props.index)
}

impl MacroDialog {
    pub fn new(props: MacroDialogProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let activation = cx.observe_window_activation(window, Self::window_activation);
        let mut dialog = Self {
            editor: session(&props),
            props,
            rows: Vec::new(),
            pick: pick::Picking::default(),
            anchor: Bounds::default(),
            recording: None,
            text_editor: None,
            focus: cx.focus_handle(),
            _activation: activation,
        };
        dialog.sync(window, cx);
        dialog
    }

    pub fn props(&self) -> &MacroDialogProps {
        &self.props
    }

    /// The macros as edited and what may be done with them.
    pub fn editor(&self) -> &MacroSession {
        &self.editor
    }

    pub fn set_props(&mut self, props: MacroDialogProps, window: &mut Window, cx: &mut Context<Self>) {
        let shape = |p: &MacroDialogProps| (p.session, p.count, p.vial_protocol, p.buffer_size, p.dummy);
        let other = shape(&props) != shape(&self.props);
        if other {
            self.recording = None;
            self.text_editor = None;
            self.editor = session(&props);
            self.rows.clear();
        } else {
            self.editor.set_table(props.picker.table.clone());
            self.editor.follow(&props.buffer);
            if props.index != self.props.index {
                self.editor.set_active(props.index);
                self.rows.clear();
            }
        }
        self.props = props;
        self.after_change(window, cx);
        if self.props.unlocked
            && let Some(write) = self.editor.unlocked()
        {
            cx.emit(MacroDialogEvent::Save(write));
        }
    }

    /// Takes a whole macro, as loading a favorite does.
    pub fn load(
        &mut self,
        actions: Vec<pipette_keyboard_data::MacroAction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.recording.is_none() && self.editor.update(actions) {
            self.after_change(window, cx);
        }
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_rows(window, cx);
        self.sync_pick(window, cx);
    }

    /// After anything changed what is edited.
    fn after_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync(window, cx);
        cx.emit(MacroDialogEvent::Changed);
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        match self.editor.save(self.props.unlocked) {
            Some(MacroSaveStep::Write(write)) => cx.emit(MacroDialogEvent::Save(write)),
            Some(MacroSaveStep::Unlock) => cx.emit(MacroDialogEvent::UnlockRequired),
            None => {}
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        // A recording keeps the dialog open.
        if self.recording.is_none() {
            self.editor.give_up();
            cx.emit(MacroDialogEvent::Close);
        }
    }

    /// Escape while a keycode is picked reverts the pick and keeps the dialog.
    /// The popover, the text editor and a text input have their own Escape.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.key != "escape" || keystroke.modifiers.modified() {
            return;
        }
        if self.editor.selected().is_none() || self.editor.popover().is_some() || self.text_editor.is_some() {
            return;
        }
        if window.context_stack().iter().any(|context| context.contains("Input")) {
            return;
        }
        cx.stop_propagation();
        self.editor.revert_edit();
        self.after_change(window, cx);
    }
}

impl Render for MacroDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.check_recording(window, cx);
        self.follow_window(window, cx);
        let palette = cx.palette();
        let editing = self.editor.selected().is_some();
        let recording = self.recording.is_some();
        let header = (!editing).then(|| self.header(cx));
        let toolbar = (!editing).then(|| self.toolbar(cx));
        let has_text =
            self.editor.actions().iter().any(|a| matches!(a, pipette_keyboard_data::MacroAction::Text(_)));
        let note = has_text.then(|| {
            div()
                .flex_shrink_0()
                .px(space(6.))
                .pb(space(2.))
                .when(editing, |this| this.pt(space(2.)))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_muted)
                .child(cx.t("editor.macro.textLayoutNote"))
        });
        let rows = self.action_rows(cx);
        let list = div()
            .id("macro-action-list")
            .test_support()
            .px(space(6.))
            .pb(space(3.))
            .flex()
            .flex_col()
            .gap(space(1.))
            .map(|list| {
                if editing {
                    list.flex_shrink_0().pt(space(6.))
                } else {
                    list.flex_1().min_h_0().overflow_y_scroll()
                }
            })
            .on_click(|_, _, cx| cx.stop_propagation())
            .children(rows);
        let picker = self.picker_area(window);
        let footer = self.footer(cx);
        let column = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .children(toolbar)
            .children(note)
            .child(list)
            .children(picker)
            .child(footer);
        let favorites = self.props.favorites.clone().filter(|_| !self.props.dummy && !editing);
        let body = div().flex().flex_1().min_h_0().overflow_hidden().child(column).children(favorites.map(
            |favorites| {
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .min_h_0()
                    .w(rem(FAVORITES_WIDTH))
                    .border_l(rem(1.))
                    .border_color(palette.edge_subtle)
                    // Keeps its room while keys are recorded.
                    .when(recording, |this| this.invisible())
                    .child(favorites)
            },
        ));
        let popover = self.popover_view();
        let content = div()
            .id("macro-content")
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .min_h_0()
            .when(!editing, |this| this.h_full())
            .on_key_down(cx.listener(Self::record_key_down))
            .capture_key_up(cx.listener(Self::record_up))
            .on_modifiers_changed(cx.listener(Self::record_modifiers))
            // A press beside the pick, the rows and the footer gives it up.
            .when(editing, |this| {
                this.on_click(cx.listener(|this, _, window, cx| {
                    this.editor.revert_edit();
                    this.after_change(window, cx);
                }))
            })
            .children(header)
            .child(body)
            .children(popover.map(|popover| {
                div().id("macro-popover").on_click(|_, _, cx| cx.stop_propagation()).child(popover)
            }));

        let this = cx.entity().downgrade();
        let title =
            cx.t_args("editor.macro.editTitle", &Args::new().with("index", self.editor.active() as f64));
        let modal = Modal::new("macro-modal", title)
            .width(if self.props.dummy { MODAL_2XL } else { MODAL_3XL })
            .wide()
            // The pick's content sets the height.
            .height(if editing { ModalHeight::Content } else { ModalHeight::Fraction(MODAL_HEIGHT_90VH) })
            .on_close(move |_, cx| {
                this.update(cx, Self::close).ok();
            })
            .child(content);
        let text_editor = self.text_editor_modal(cx);
        div()
            // Before the dialog's own Escape.
            .capture_key_down(cx.listener(Self::key_down))
            .child(modal)
            .children(text_editor)
    }
}
