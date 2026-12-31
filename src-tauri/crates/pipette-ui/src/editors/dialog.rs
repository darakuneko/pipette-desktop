// SPDX-License-Identifier: GPL-2.0-or-later
//! The dialog of one dynamic entry (KeycodeEntryModalShell.tsx): its keycode
//! fields with the picker, the settings of its kind, Clear, Revert and Save,
//! and beside them the column of the entry's favorites.
//!
//! The owner keeps an `Entity<EntryDialog>` while the dialog is open, draws
//! it, gives it [`EntryDialogProps`] again whenever one of them changes, and
//! acts on [`EntryDialogEvent`]s:
//!
//! - [`EntryDialogEvent::Save`]: write the entry to the keyboard (a keyboard
//!   from a file keeps it in memory only). Once it is written, give the new
//!   entry and drop the dialog; when writing fails, keep it, so that the input
//!   stays.
//! - [`EntryDialogEvent::UnlockRequired`]: open the unlock dialog. When the
//!   keyboard is unlocked, give `unlocked`: the dialog sends the Save that
//!   waited.
//! - [`EntryDialogEvent::Close`]: drop the dialog.
//! - [`EntryDialogEvent::Changed`]: the edited entry changed; the favorites
//!   column reads [`EntryDialog::draft`].
//!
//! When the keyboard goes away, or has no entry `index` any more, the owner
//! drops the dialog. An entry changed from outside is given as it is: the
//! dialog follows it only while nothing unsaved was typed.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, ElementId, Entity, EventEmitter, IntoElement, KeyDownEvent, Render,
    SharedString, Subscription, TestSupportExt as _, Window, div,
};

use super::model::{Draft, Entry, SaveStep, read_term};
use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, ConfirmButton, IconButton, Modal, ModalHeight, NumberEvent, NumberState,
    new_number_state,
};
use crate::i18n::{self, Args, Translate as _};
use crate::metrics::{LINE_LG, MODAL_EDITOR, MODAL_HEIGHT_80VH, MODAL_WIDE, TEXT_LG, rem, space, to_pixels};
use crate::picker::entries::EntryKind;
use crate::picker::{Field, FieldEditor, FieldEditorEvent, FieldEditorProps};
use crate::theme::ActivePalette as _;

pub(in crate::editors) mod props;
mod settings;

pub use props::{EntryDialogEvent, EntryDialogProps};
use props::{dialog_picker, prefix, title_key};

/// The width of the favorites column (`w-macro-editor`).
const FAVORITES_WIDTH: f32 = 456.;
/// The height of the dialog around the picker: the padding and the field.
const AROUND_PICKER: f32 = 112.;

/// What the field editor was last built for, apart from the entry.
#[derive(Default, PartialEq)]
struct Shown {
    language: String,
    picker_height: f32,
}

pub struct EntryDialog {
    props: EntryDialogProps,
    draft: Draft,
    /// Counts the entries the fields were started for.
    generation: u64,
    fields: Entity<FieldEditor>,
    term: Option<(Entity<NumberState>, Subscription)>,
    shown: Shown,
    _fields_events: Subscription,
}

impl EventEmitter<EntryDialogEvent> for EntryDialog {}

impl EntryDialog {
    pub fn new(props: EntryDialogProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let draft = Draft::new(props.entry);
        let shown = Self::measure(window, cx);
        let editor = Self::field_props(&props, &draft, 0, &shown, cx);
        let fields = cx.new(|cx| FieldEditor::new("entry-fields", editor, window, cx));
        let events = cx.subscribe_in(&fields, window, Self::on_field);
        let mut dialog =
            Self { props, draft, generation: 0, fields, term: None, shown, _fields_events: events };
        dialog.build_term(window, cx);
        dialog
    }

    pub fn props(&self) -> &EntryDialogProps {
        &self.props
    }

    /// The entry as edited and what may be done with it.
    pub fn draft(&self) -> &Draft {
        &self.draft
    }

    /// The keycode fields and their picker.
    pub fn fields(&self) -> &Entity<FieldEditor> {
        &self.fields
    }

    pub fn set_props(&mut self, props: EntryDialogProps, window: &mut Window, cx: &mut Context<Self>) {
        let other = (props.session, props.index, props.entry.kind())
            != (self.props.session, self.props.index, self.props.entry.kind());
        let replaced = if other {
            self.draft = Draft::new(props.entry);
            true
        } else {
            self.draft.follow(props.entry)
        };
        self.props = props;
        if replaced {
            self.generation += 1;
        }
        if other {
            self.build_term(window, cx);
        }
        self.sync(window, cx);
        if replaced {
            self.show_term(window, cx);
            cx.emit(EntryDialogEvent::Changed);
        }
        if self.props.unlocked
            && let Some(entry) = self.draft.unlocked()
        {
            cx.emit(EntryDialogEvent::Save { index: self.props.index, entry });
        }
        cx.notify();
    }

    /// Takes a whole entry, as loading a favorite does. One of another kind is
    /// not taken.
    pub fn load(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.replace(entry) {
            self.generation += 1;
            self.sync(window, cx);
            self.show_term(window, cx);
            self.changed(cx);
        }
    }

    // ---------- The fields ----------

    fn measure(window: &Window, cx: &App) -> Shown {
        let area = crate::shell::content_bounds(window, cx);
        let height = area.size.height / to_pixels(1., window) * MODAL_HEIGHT_80VH;
        Shown {
            language: i18n::catalog(cx).language().to_owned(),
            picker_height: (height - AROUND_PICKER).max(200.),
        }
    }

    fn field_props(
        props: &EntryDialogProps,
        draft: &Draft,
        generation: u64,
        shown: &Shown,
        cx: &App,
    ) -> FieldEditorProps {
        let entry = draft.entry();
        let fields = entry
            .field_names()
            .iter()
            .zip(entry.codes())
            .map(|(&(key, number), code)| {
                let label = match number {
                    Some(number) => cx.t_args(key, &Args::new().with("number", f64::from(number))),
                    None => cx.t(key),
                };
                Field { label, value: i64::from(code) }
            })
            .collect();
        let identity = format!("{:?}-{}-{}-{generation}", entry.kind(), props.session, props.index);
        FieldEditorProps {
            entry: identity.into(),
            fields,
            picker: dialog_picker(&props.picker),
            quick_select: props.quick_select,
            picker_height: shown.picker_height,
        }
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let props = Self::field_props(&self.props, &self.draft, self.generation, &self.shown, cx);
        self.fields.update(cx, |fields, cx| fields.set_props(props, window, cx));
    }

    /// After the user changed the edited entry.
    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(EntryDialogEvent::Changed);
        cx.notify();
    }

    fn on_field(
        &mut self,
        _: &Entity<FieldEditor>,
        event: &FieldEditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            FieldEditorEvent::Changed { field, code } => {
                if let Ok(code) = u16::try_from(code) {
                    self.draft.set_code(field, code);
                    self.sync(window, cx);
                    self.changed(cx);
                }
            }
            FieldEditorEvent::SelectionChanged(_) => cx.notify(),
        }
    }

    // ---------- The tapping term ----------

    fn build_term(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.term = match self.draft.entry() {
            Entry::TapDance(entry) => {
                let state = new_number_state(window, cx, i64::from(entry.tapping_term), 0..=10_000);
                let events = cx.subscribe_in(&state, window, Self::on_term);
                Some((state, events))
            }
            _ => None,
        };
    }

    fn show_term(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Entry::TapDance(entry), Some((state, _))) = (self.draft.entry(), &self.term) {
            state.update(cx, |state, cx| state.set_value(i64::from(entry.tapping_term), window, cx));
        }
    }

    /// The term follows each keystroke.
    fn on_term(
        &mut self,
        state: &Entity<NumberState>,
        event: &NumberEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = match *event {
            NumberEvent::Edit(_) => {
                let Some(term) = read_term(&state.read(cx).text(cx)) else { return };
                state.update(cx, |state, cx| {
                    if term.rewrite {
                        state.set_value(i64::from(term.value), window, cx);
                    } else {
                        state.hold(i64::from(term.value));
                    }
                });
                term.value
            }
            NumberEvent::Commit(value) => u16::try_from(value).unwrap_or(0),
        };
        self.draft.set_tapping_term(value);
        self.changed(cx);
    }

    // ---------- The buttons ----------

    fn press_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.press_clear() {
            self.generation += 1;
            self.sync(window, cx);
            self.show_term(window, cx);
            self.changed(cx);
        }
        cx.notify();
    }

    fn press_revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.press_revert() {
            self.generation += 1;
            self.sync(window, cx);
            self.show_term(window, cx);
            self.changed(cx);
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let table = self.props.picker.table.clone();
        match self.draft.save(|code| table.is_reset_keycode(code), self.props.unlocked) {
            Some(SaveStep::Write(entry)) => {
                cx.emit(EntryDialogEvent::Save { index: self.props.index, entry })
            }
            Some(SaveStep::Unlock) => cx.emit(EntryDialogEvent::UnlockRequired),
            None => {}
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.draft.give_up();
        cx.emit(EntryDialogEvent::Close);
    }

    /// Escape with a field selected leaves the field, not the dialog. A text
    /// input and the popover have their own Escape.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.key != "escape" || keystroke.modifiers.modified() {
            return;
        }
        let fields = self.fields.read(cx);
        if fields.selected().is_none() || fields.popover().is_some() {
            return;
        }
        if window.context_stack().iter().any(|context| context.contains("Input")) {
            return;
        }
        cx.stop_propagation();
        self.fields.update(cx, |fields, cx| fields.cancel(window, cx));
    }

    fn footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let id = prefix(self.draft.entry().kind());
        let part = |name: &str| ElementId::Name(format!("{id}-modal-{name}").into());
        let (clear, revert, save) = (cx.entity(), cx.entity(), cx.entity());
        div()
            .flex()
            .justify_end()
            .gap(space(2.))
            .pt(space(4.))
            .child(
                ConfirmButton::new(
                    part("clear"),
                    cx.t("common.clear"),
                    cx.t("common.confirmClear"),
                    self.draft.clear.confirming,
                )
                .on_click(move |_, window, cx| {
                    clear.update(cx, |this, cx| this.press_clear(window, cx));
                }),
            )
            .child(
                ConfirmButton::new(
                    part("revert"),
                    cx.t("common.revert"),
                    cx.t("common.confirmRevert"),
                    self.draft.revert.confirming,
                )
                .on_click(move |_, window, cx| {
                    revert.update(cx, |this, cx| this.press_revert(window, cx));
                }),
            )
            .child(
                Button::new(part("save"), cx.t("common.save"))
                    .variant(ButtonVariant::Primary)
                    .disabled(!self.draft.has_changes())
                    .on_click(move |_, _, cx| {
                        save.update(cx, |this, cx| this.save(cx));
                    }),
            )
            .into_any_element()
    }
}

impl Render for EntryDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = Self::measure(window, cx);
        if shown != self.shown {
            self.shown = shown;
            self.sync(window, cx);
        }
        let palette = cx.palette();
        let kind = self.draft.entry().kind();
        let id = prefix(kind);
        let dummy_tap_dance = kind == EntryKind::TapDance && self.props.dummy;
        let favorites = self.props.favorites.clone().filter(|_| !dummy_tap_dance);
        let width = if dummy_tap_dance { MODAL_WIDE } else { MODAL_EDITOR };
        let selected = self.fields.read(cx).selected().is_some();
        let title: SharedString =
            cx.t_args(title_key(kind), &Args::new().with("index", self.props.index as f64));

        let this = cx.entity().downgrade();
        let header = (!selected).then(|| {
            let close = this.clone();
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .px(space(6.))
                .pt(space(6.))
                .pb(space(4.))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(TEXT_LG)
                        .line_height(LINE_LG)
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(title.clone()),
                )
                .child(
                    IconButton::new(
                        ElementId::Name(format!("{id}-modal-close").into()),
                        IconName::X,
                        cx.t("common.close"),
                    )
                    .on_click(move |_, _, cx| {
                        close.update(cx, Self::close).ok();
                    }),
                )
        });

        let width_px =
            to_pixels(width.0 * 16., window).min(crate::shell::content_bounds(window, cx).size.width * 0.95);
        // The room of the left column, in design pixels.
        let column = width_px / to_pixels(1., window)
            - if favorites.is_some() && !selected { FAVORITES_WIDTH } else { 0. };
        let before = (!selected).then(|| self.enabled_row(cx)).flatten();
        let after = (!selected).then(|| self.settings(column, cx)).flatten();
        let footer = (!selected).then(|| self.footer(cx));
        let left = div().flex_1().min_w_0().min_h_0().flex().flex_col().child(
            div()
                .id(ElementId::Name(format!("{id}-modal-body").into()))
                .test_support()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(space(6.))
                .pb(space(6.))
                .pt(space(if selected { 6. } else { 1. }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(space(2.))
                        .children(before)
                        .child(self.fields.clone())
                        .children(after),
                )
                .children(footer),
        );
        let body = div().flex().flex_1().min_h_0().overflow_hidden().child(left).children(
            favorites.filter(|_| !selected).map(|column| {
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .min_h_0()
                    .w(rem(FAVORITES_WIDTH))
                    .border_l(rem(1.))
                    .border_color(palette.edge_subtle)
                    .child(column)
            }),
        );

        let close = this.clone();
        let modal = Modal::new(ElementId::Name(format!("{id}-modal").into()), title)
            .width(width)
            .wide()
            .height(ModalHeight::Fraction(MODAL_HEIGHT_80VH))
            .on_close(move |_, cx| {
                close.update(cx, Self::close).ok();
            })
            .child(div().flex().flex_col().h_full().min_h_0().children(header).child(body));
        // Before the dialog's own Escape.
        div().capture_key_down(cx.listener(Self::key_down)).child(modal)
    }
}
