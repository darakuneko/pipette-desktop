// SPDX-License-Identifier: GPL-2.0-or-later
//! The dialog's header, the toolbar over the action list, the notes and the
//! footer's buttons.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, ElementId, IntoElement, Role, SharedString, TestSupportExt as _, div,
};

use super::MacroDialog;
use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, ConfirmButton, IconButton, RemStyled as _, Select, SelectOption,
};
use crate::editors::macros::session::{ActionKind, MacroSession};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_LG, LINE_XS, RADIUS, TEXT_LG, TEXT_XS, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// A button over the action list: `rounded bg-surface-dim px-2.5 py-1
/// text-xs`.
fn small_button(
    id: &'static str,
    label: SharedString,
    disabled: bool,
    danger: bool,
    cx: &App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let palette = cx.palette();
    let (fill, hover, text) = if danger {
        (palette.danger, palette.danger, palette.content_inverse)
    } else {
        (palette.surface_dim, palette.surface_raised, palette.content)
    };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .rounded(RADIUS)
        .border_rem(1.)
        .border_color(with_alpha(palette.accent, 0.))
        .bg(fill)
        .px(space(2.5))
        .py(space(1.))
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .text_color(text)
        .when(disabled, |this| this.opacity(0.5))
        .when(!disabled, |this| {
            let accent = palette.accent;
            this.cursor_pointer()
                .tab_index(0)
                .focus_visible(move |style| style.border_color(accent))
                .hover(move |style| style.bg(hover))
        })
        .child(label)
}

impl MacroDialog {
    pub(super) fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let title =
            cx.t_args("editor.macro.editTitle", &Args::new().with("index", self.editor.active() as f64));
        let this = cx.entity().downgrade();
        let close = self.recording.is_none().then(|| {
            IconButton::new("macro-modal-close", IconName::X, cx.t("common.close")).on_click(
                move |_, _, cx| {
                    this.update(cx, Self::close).ok();
                },
            )
        });
        div()
            .flex_shrink_0()
            .px(space(6.))
            .pt(space(6.))
            .pb(space(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(TEXT_LG)
                            .line_height(LINE_LG)
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .children(close),
            )
            .child(
                div()
                    .mt(space(1.))
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(palette.warning)
                    .child(cx.t("editor.macro.unlockWarning")),
            )
            .into_any_element()
    }

    /// The memory used and the buttons that add to the macro.
    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let macros = self.editor.macros();
        let memory = cx.t_args(
            "editor.macro.memoryUsage",
            &Args::new().with("used", macros.memory_used() as f64).with("total", macros.memory_size() as f64),
        );
        let recording = self.recording.is_some();
        let disabled = recording || self.editor.locked();
        let add = cx.t("editor.macro.addAction");
        // The first entry names the list and adds nothing.
        let mut options = vec![SelectOption::new("", add.clone())];
        options
            .extend(ActionKind::ALL.iter().map(|kind| SelectOption::new(kind.id(), cx.t(kind.label_key()))));
        let (on_add, on_record, on_text) =
            (cx.entity().downgrade(), cx.entity().downgrade(), cx.entity().downgrade());
        let select = Select::new("macro-add-action", add, options, "").disabled(disabled).on_change(
            move |value, window, cx| {
                let kind = ActionKind::ALL.into_iter().find(|kind| kind.id() == value.as_ref());
                on_add
                    .update(cx, |this, cx| {
                        if let Some(kind) = kind {
                            this.editor.add(kind);
                            this.after_change(window, cx);
                        }
                    })
                    .ok();
            },
        );
        let record_label = cx.t(if recording { "editor.macro.stopRecording" } else { "editor.macro.record" });
        let off = !recording && self.editor.locked();
        let record =
            small_button("macro-record", record_label, off, recording, cx).on_click(move |_, window, cx| {
                on_record
                    .update(cx, |this, cx| {
                        if this.editor.locked() {
                            return;
                        }
                        if this.recording.is_some() {
                            this.stop_recording(window, cx);
                        } else {
                            this.start_recording(window, cx);
                        }
                    })
                    .ok();
            });
        let text =
            small_button("macro-text-editor-btn", cx.t("editor.macro.textEditor"), disabled, false, cx)
                .on_click(move |_, window, cx| {
                    on_text.update(cx, |this, cx| this.open_text_editor(window, cx)).ok();
                });
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(space(2.))
            .px(space(6.))
            .pt(space(2.))
            .pb(space(3.))
            .child(
                div()
                    .id("macro-memory")
                    .test_support()
                    .aria_label(memory.clone())
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(if macros.fits() { palette.content_muted } else { palette.danger })
                    .child(memory),
            )
            .child(div().flex_1())
            .child(select)
            .child(record.test_support())
            .child(text.test_support())
            .into_any_element()
    }

    /// What keeps the macros from being written or the shown one from being
    /// changed.
    pub(super) fn notes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let palette = cx.palette();
        let macros = self.editor.macros();
        let mut notes: Vec<(SharedString, bool)> = Vec::new();
        if let Some(bytes) = macros.locked_bytes(self.editor.active()) {
            let hex: Vec<String> = bytes.iter().take(24).map(|b| format!("{b:02X}")).collect();
            let more = if bytes.len() > 24 { " \u{2026}" } else { "" };
            let args = Args::new().with("bytes", format!("{}{more}", hex.join(" ")));
            notes.push((cx.t_args("editor.macro.unshownContent", &args), false));
        }
        if !macros.fits() {
            notes.push((cx.t("editor.macro.tooLarge"), true));
        }
        for invalid in macros.invalid_texts() {
            let name = cx.t_args("editor.macro.editTitle", &Args::new().with("index", invalid.index as f64));
            let message = cx.t("editor.macro.asciiOnly");
            notes.push((format!("{name}: {message} ({})", invalid.characters).into(), true));
        }
        if self.editor.refused() {
            notes.push((cx.t("editor.keymap.keyPopover.macroCodeUnsupported"), true));
        }
        notes
            .into_iter()
            .enumerate()
            .map(|(at, (text, danger))| {
                div()
                    .id(ElementId::Name(format!("macro-note-{at}").into()))
                    .test_support()
                    .aria_label(text.clone())
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(if danger { palette.danger } else { palette.warning })
                    .child(text)
                    .into_any_element()
            })
            .collect()
    }

    pub(super) fn footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let recording = self.recording.is_some();
        let editing = self.editor.selected().is_some();
        let this = cx.entity();
        let confirm = |id: &'static str,
                       label: SharedString,
                       confirm: SharedString,
                       armed: bool,
                       disabled: bool,
                       press: fn(&mut MacroSession)| {
            let this = this.clone();
            ConfirmButton::new(id, label, confirm, armed).disabled(disabled).on_click(move |_, window, cx| {
                this.update(cx, |this, cx| {
                    press(&mut this.editor);
                    this.after_change(window, cx);
                });
            })
        };
        let list = (!editing).then(|| {
            [
                confirm(
                    "macro-clear",
                    cx.t("common.clear"),
                    cx.t("common.confirmClear"),
                    self.editor.clear.confirming,
                    recording,
                    MacroSession::press_clear,
                ),
                confirm(
                    "macro-revert",
                    cx.t("common.revert"),
                    cx.t("common.confirmRevert"),
                    self.editor.revert.confirming,
                    recording,
                    MacroSession::press_revert,
                ),
            ]
        });
        let edit_revert = (editing && self.editor.is_existing_edit()).then(|| {
            confirm(
                "macro-edit-revert",
                cx.t("common.revert"),
                cx.t("common.confirmRevert"),
                self.editor.edit_revert.confirming,
                recording || !self.editor.has_pending_edit(),
                MacroSession::press_edit_revert,
            )
        });
        let enabled =
            !recording && if editing { self.editor.has_pending_edit() } else { self.editor.can_save() };
        let save = cx.entity();
        let save = Button::new("macro-save", cx.t("common.save"))
            .variant(ButtonVariant::Primary)
            .disabled(!enabled)
            .on_click(move |_, window, cx| {
                save.update(cx, |this, cx| {
                    if this.editor.selected().is_some() {
                        this.editor.commit_edit();
                        this.after_change(window, cx);
                    } else {
                        this.save(cx);
                    }
                });
            });
        div()
            .id("macro-footer")
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(space(1.))
            .px(space(6.))
            .py(space(3.))
            // A press here keeps the pick.
            .on_click(|_, _, cx| cx.stop_propagation())
            .children(self.notes(cx))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(space(2.))
                    .children(list.into_iter().flatten())
                    .children(edit_revert)
                    .child(save),
            )
            .into_any_element()
    }
}
