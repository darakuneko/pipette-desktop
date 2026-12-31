// SPDX-License-Identifier: GPL-2.0-or-later
//! The macro as text (MacroTextEditor.tsx): the macro JSON of the shown macro
//! in a dialog of its own. Nothing is taken until it is applied.

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, Focusable as _, IntoElement, Role, Subscription, TestSupportExt as _,
    Window, div,
};
use pipette_keyboard_data::macros::macro_actions_to_json;

use super::MacroDialog;
use crate::components::{Button, ButtonVariant, Modal, TextArea, new_textarea_state};
use crate::editors::macros::json::{Refusal, parse_actions};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, MODAL_APP, TEXT_SM, TEXT_XS, space};
use crate::theme::ActivePalette as _;

pub(super) struct TextEditor {
    pub(super) input: Entity<TextareaState>,
    /// Why the text cannot be applied.
    refusal: Option<Refusal>,
    _events: Subscription,
}

impl MacroDialog {
    pub(super) fn open_text_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recording.is_some() || self.editor.locked() {
            return;
        }
        let table = &self.props.picker.table;
        let text = macro_actions_to_json(self.editor.actions(), table);
        let input = new_textarea_state(window, cx, 8);
        input.update(cx, |input, cx| {
            input.set_value(text.clone(), window, cx);
            input.focus(window, cx);
            // All of it, so that what is typed or pasted takes its place.
            input.select_all(window, cx);
        });
        let events = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                let text = input.read(cx).value();
                let refusal = parse_actions(&text, this.props.vial_protocol, &this.props.picker.table).err();
                if let Some(editor) = &mut this.text_editor {
                    editor.refusal = refusal;
                    cx.notify();
                }
            }
        });
        let refusal = parse_actions(&text, self.props.vial_protocol, table).err();
        self.text_editor = Some(TextEditor { input, refusal, _events: events });
        cx.notify();
    }

    fn close_text_editor(&mut self, cx: &mut Context<Self>) {
        self.text_editor = None;
        cx.notify();
    }

    fn apply_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.text_editor else { return };
        let text = editor.input.read(cx).value();
        match parse_actions(&text, self.props.vial_protocol, &self.props.picker.table) {
            Ok(actions) => {
                self.text_editor = None;
                self.editor.update(actions);
                self.after_change(window, cx);
            }
            Err(refusal) => {
                if let Some(editor) = &mut self.text_editor {
                    editor.refusal = Some(refusal);
                }
                cx.notify();
            }
        }
    }

    /// The text field of the open text editor.
    pub fn text_input(&self) -> Option<&Entity<TextareaState>> {
        self.text_editor.as_ref().map(|editor| &editor.input)
    }

    pub(super) fn text_editor_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.text_editor.as_ref()?;
        let palette = cx.palette();
        let title = cx.t("editor.macro.textEditorTitle");
        let (this, cancel, apply) = (cx.entity(), cx.entity(), cx.entity());
        let error = editor.refusal.as_ref().map(|refusal| {
            let text = refusal.message(cx);
            div()
                .id("macro-text-editor-error")
                .role(Role::Status)
                .aria_label(text.clone())
                .mt(space(1.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.danger)
                .child(text)
                .test_support()
        });
        let buttons = div()
            .mt(space(3.))
            .flex()
            .justify_end()
            .gap(space(2.))
            .child(
                Button::new("macro-text-editor-cancel", cx.t("common.cancel"))
                    .variant(ButtonVariant::FileAction)
                    .on_click(move |_, _, cx| {
                        cancel.update(cx, Self::close_text_editor);
                    }),
            )
            .child(
                Button::new("macro-text-editor-apply", cx.t("common.save"))
                    .variant(ButtonVariant::Primary)
                    .disabled(editor.refusal.is_some())
                    .on_click(move |_, window, cx| {
                        apply.update(cx, |this, cx| this.apply_text(window, cx));
                    }),
            );
        let content = div()
            .p(space(4.))
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(space(3.))
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .child(title.clone()),
            )
            .child(TextArea::new("macro-text-editor-textarea", &editor.input, title.clone()))
            .children(error)
            .child(buttons);
        Some(
            Modal::new("macro-text-editor", title)
                // The text, not the panel, takes the keys.
                .initial_focus(&editor.input.focus_handle(cx))
                .width(MODAL_APP)
                .escape_from_input()
                .on_close(move |_, cx| {
                    this.update(cx, Self::close_text_editor);
                })
                .child(content)
                .into_any_element(),
        )
    }
}
