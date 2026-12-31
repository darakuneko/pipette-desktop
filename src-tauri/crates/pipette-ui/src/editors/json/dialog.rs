// SPDX-License-Identifier: GPL-2.0-or-later
//! The dialog editing everything of one kind as JSON (JsonEditorModal.tsx).
//!
//! The owner keeps an `Entity<JsonDialog>` while it is open, draws it, gives
//! it [`JsonDialogProps`] again whenever one of them changes, and acts on
//! [`JsonDialogEvent`]s. Open the macro editor on an unlocked keyboard only.
//!
//! - [`JsonDialogEvent::Apply`]: write the entries, one after another, or the
//!   macro buffer. Once written, drop the dialog; when writing fails, keep it
//!   and give the message to [`JsonDialog::set_error`].
//! - [`JsonDialogEvent::UnlockRequired`]: open the unlock dialog, then give
//!   `unlocked`: the dialog sends the Apply that waited.
//! - [`JsonDialogEvent::Export`]: save the text to a file named `name`
//!   followed by the time.
//! - [`JsonDialogEvent::Close`]: drop the dialog.
//!
//! The typed text is never replaced: a change of the keyboard from outside
//! shows in what Apply writes, which is what the user changed in the text.

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, IntoElement, Render, Role, SharedString, Subscription,
    TestSupportExt as _, Window, div,
};
use std::sync::Arc;

use pipette_keycodes::KeycodeTable;

use super::model::{Held, JsonDocument, JsonError, JsonWrite};
use crate::components::{
    Button, ButtonVariant, Modal, ModalHeader, ModalHeaderStyle, TextArea, new_textarea_state,
};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_XS, MODAL_MD, TEXT_XS, space};
use crate::picker::entries::EntryKind;
use crate::theme::ActivePalette as _;

#[derive(Clone)]
pub struct JsonDialogProps {
    /// Changes with another keyboard or connection.
    pub session: u64,
    pub kind: EntryKind,
    /// Everything of the kind, as the keyboard holds it.
    pub held: Held,
    pub table: Arc<KeycodeTable>,
    pub vial_protocol: i32,
    pub unlocked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum JsonDialogEvent {
    Apply(JsonWrite),
    UnlockRequired,
    Export { name: SharedString, text: SharedString },
    Close,
}

pub struct JsonDialog {
    props: JsonDialogProps,
    document: JsonDocument,
    input: Entity<TextareaState>,
    /// The text as last read, so that only typing counts as a change.
    text: SharedString,
    error: Option<SharedString>,
    /// An Apply waits for the unlock.
    pending: bool,
    _events: Subscription,
}

impl EventEmitter<JsonDialogEvent> for JsonDialog {}

/// The name of the kind in export file names.
fn export_name(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Macro => "macro",
        EntryKind::TapDance => "td",
        EntryKind::Combo => "combo",
        EntryKind::KeyOverride => "ko",
        EntryKind::AltRepeatKey => "ark",
    }
}

fn message(kind: EntryKind, error: &JsonError, cx: &App) -> SharedString {
    let key = |name: &str| {
        let editor = match kind {
            EntryKind::Macro => "macro",
            EntryKind::TapDance => "tapDance",
            EntryKind::Combo => "combo",
            EntryKind::KeyOverride => "keyOverride",
            EntryKind::AltRepeatKey => "altRepeatKey",
        };
        format!("editor.{editor}.{name}")
    };
    let at = |index: usize| Args::new().with("index", index as f64);
    match error {
        JsonError::Invalid => cx.t(&key("invalidJson")),
        JsonError::Entry(index) if kind == EntryKind::Macro => {
            cx.t_args(&key("invalidMacroEntry"), &at(*index))
        }
        JsonError::Entry(index) => cx.t_args(&key("invalidEntry"), &at(*index)),
        JsonError::UnknownKeycode(name) => {
            // A macro's message is the Tap Dance one, which says only the name.
            let key = if kind == EntryKind::Macro {
                "editor.tapDance.unknownKeycode".to_owned()
            } else {
                key("unknownKeycode")
            };
            cx.t_args(&key, &Args::new().with("keycode", name.clone()))
        }
        JsonError::TappingTerm => cx.t("editor.tapDance.invalidTappingTerm"),
        JsonError::Locked(index) => {
            let name = cx.t_args("editor.macro.editTitle", &at(*index));
            let note = cx.t_args("editor.macro.unshownContent", &Args::new().with("bytes", "\u{2026}"));
            format!("{name}: {note}").into()
        }
        JsonError::TooLarge { used, size } => cx.t_args(
            "editor.macro.memoryUsage",
            &Args::new().with("used", *used as f64).with("total", *size as f64),
        ),
    }
}

impl JsonDialog {
    pub fn new(props: JsonDialogProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let document = JsonDocument::new(props.kind, &props.held, &props.table);
        let input = new_textarea_state(window, cx, 20);
        let text = SharedString::from(document.initial());
        input.update(cx, |input, cx| input.set_value(text.clone(), window, cx));
        let events = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let text = input.read(cx).value();
                this.typed(text, cx);
            }
        });
        Self { props, document, input, text, error: None, pending: false, _events: events }
    }

    pub fn props(&self) -> &JsonDialogProps {
        &self.props
    }

    pub fn input(&self) -> &Entity<TextareaState> {
        &self.input
    }

    pub fn set_props(&mut self, props: JsonDialogProps, window: &mut Window, cx: &mut Context<Self>) {
        let other = (props.session, props.kind) != (self.props.session, self.props.kind);
        self.props = props;
        if other {
            self.document = JsonDocument::new(self.props.kind, &self.props.held, &self.props.table);
            self.text = self.document.initial().into();
            let text = self.text.clone();
            self.input.update(cx, |input, cx| input.set_value(text, window, cx));
            self.error = None;
            self.pending = false;
        }
        if self.props.unlocked && std::mem::take(&mut self.pending) {
            self.apply(cx);
        }
        cx.notify();
    }

    /// Why the owner could not write what was applied.
    pub fn set_error(&mut self, error: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.error = Some(error.into());
        cx.notify();
    }

    fn read(&self) -> Result<JsonWrite, JsonError> {
        let props = &self.props;
        self.document.read(&self.text, &props.held, props.vial_protocol, &props.table)
    }

    fn typed(&mut self, text: SharedString, cx: &mut Context<Self>) {
        if text == self.text {
            return;
        }
        self.text = text;
        // What was applied is no longer what is typed.
        self.pending = false;
        self.error = self.read().err().map(|error| message(self.props.kind, &error, cx));
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        match self.read() {
            Ok(write) => {
                self.error = None;
                let resets =
                    write.codes(&self.props.held).into_iter().any(|c| self.props.table.is_reset_keycode(c));
                if resets && !self.props.unlocked {
                    self.pending = true;
                    cx.emit(JsonDialogEvent::UnlockRequired);
                } else {
                    cx.emit(JsonDialogEvent::Apply(write));
                }
            }
            Err(error) => self.error = Some(message(self.props.kind, &error, cx)),
        }
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.pending = false;
        cx.emit(JsonDialogEvent::Close);
    }

    fn buttons(&self, cx: &mut Context<Self>) -> AnyElement {
        let (export, cancel, apply) = (cx.entity(), cx.entity(), cx.entity());
        div()
            .mt(space(4.))
            .flex()
            .items_center()
            .child(
                Button::new("json-editor-export", cx.t("layoutStore.export"))
                    .variant(ButtonVariant::FileAction)
                    .on_click(move |_, _, cx| {
                        export.update(cx, |this, cx| {
                            let name = format!("pipette-fav-{}-current-all", export_name(this.props.kind));
                            cx.emit(JsonDialogEvent::Export { name: name.into(), text: this.text.clone() });
                        });
                    }),
            )
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .gap(space(2.))
                    .child(
                        Button::new("json-editor-cancel", cx.t("common.cancel"))
                            .variant(ButtonVariant::FileAction)
                            .on_click(move |_, _, cx| {
                                cancel.update(cx, Self::close);
                            }),
                    )
                    .child(
                        Button::new("json-editor-apply", cx.t("common.save"))
                            .variant(ButtonVariant::Primary)
                            .disabled(self.error.is_some())
                            .on_click(move |_, _, cx| {
                                apply.update(cx, Self::apply);
                            }),
                    ),
            )
            .into_any_element()
    }
}

impl Render for JsonDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let title = cx.t(if self.props.kind == EntryKind::TapDance {
            "editor.tapDance.jsonEditorTitle"
        } else {
            "editor.tapDance.editJson"
        });
        let warning = (self.props.kind == EntryKind::Macro).then(|| {
            div()
                .mb(space(3.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.warning)
                .child(cx.t("editor.macro.unlockWarning"))
        });
        let error = self.error.clone().map(|error| {
            div()
                .id("json-editor-error")
                .role(Role::Status)
                .aria_label(error.clone())
                .mt(space(1.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.danger)
                .child(error)
                .test_support()
        });
        let this = cx.entity().downgrade();
        let close = this.clone();
        let header = ModalHeader::new(title.clone(), "json-editor-close", move |_, cx| {
            close.update(cx, Self::close).ok();
        })
        .style(ModalHeaderStyle::Plain);
        let content = div()
            .p(space(6.))
            .flex()
            .flex_col()
            .child(header)
            .children(warning)
            .child(TextArea::new("json-editor-textarea", &self.input, title.clone()).small())
            .children(error)
            .child(self.buttons(cx));
        Modal::new("json-editor", title)
            .plain()
            .width(MODAL_MD)
            .escape_from_input()
            .on_close(move |_, cx| {
                this.update(cx, Self::close).ok();
            })
            .child(content)
    }
}
