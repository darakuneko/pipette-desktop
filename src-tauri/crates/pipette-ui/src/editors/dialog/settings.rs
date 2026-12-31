// SPDX-License-Identifier: GPL-2.0-or-later
//! What a kind's dialog shows beside its keycode fields: the enable box of
//! Key Override and Alt Repeat Key above them, and below them the tapping
//! term, the layer and modifier masks and the options.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, ElementId, FontWeight, IntoElement, SharedString, div};

use super::EntryDialog;
use crate::components::{Checkbox, NumberInput};
use crate::editors::model::Entry;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, TEXT_SM, rem, space};
use crate::picker::entries::{ALT_REPEAT_KEY_OPTIONS, KEY_OVERRIDE_OPTIONS};
use crate::picker::{LayerPicker, ModifierPicker};
use crate::theme::ActivePalette as _;

/// The label column (`min-w-modifier`).
const LABEL_WIDTH: f32 = 140.;

fn label(text: SharedString) -> gpui_kit::Div {
    div().min_w(rem(LABEL_WIDTH)).text_size(TEXT_SM).line_height(LINE_SM).child(text)
}

impl EntryDialog {
    pub(super) fn enabled_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entry = self.draft.entry();
        let checked = entry.enabled()?;
        let (id, key) = match entry {
            Entry::KeyOverride(_) => ("ko-enabled", "editor.keyOverride.enabled"),
            _ => ("ar-enabled", "editor.altRepeatKey.enabled"),
        };
        let text = cx.t(key);
        let this = cx.entity();
        let checkbox = Checkbox::new(id, text.clone(), checked)
            .hide_label()
            .disabled(!self.draft.can_enable())
            .on_change(move |_, _, cx| {
                this.update(cx, |this, cx| {
                    this.draft.toggle_enabled();
                    this.changed(cx);
                });
            });
        let row = div().flex().items_center().gap(space(3.));
        Some(row.child(label(text).text_color(cx.palette().content)).child(checkbox).into_any_element())
    }

    /// One modifier mask under the text key `key`.
    fn mask(&self, id: &'static str, key: &'static str, value: u8, cx: &mut Context<Self>) -> ModifierPicker {
        let this = cx.entity();
        ModifierPicker::new(id, cx.t(key), value).horizontal().on_change(move |mask, _, cx| {
            this.update(cx, |this, cx| {
                this.draft.set_mods(key, mask);
                this.changed(cx);
            });
        })
    }

    fn options(
        &self,
        key: &'static str,
        names: &'static [&'static str],
        value: u8,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let boxes: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(bit, name)| {
                let flag = 1 << bit;
                let this = cx.entity();
                let id = ElementId::Name(format!("entry-option-{bit}").into());
                Checkbox::new(id, *name, value & flag != 0).on_change(move |_, _, cx| {
                    this.update(cx, |this, cx| {
                        this.draft.toggle_option(flag);
                        this.changed(cx);
                    });
                })
            })
            .collect();
        div()
            .flex()
            .items_start()
            .gap(space(3.))
            .child(label(cx.t(key)).pt(space(0.5)).font_weight(FontWeight::MEDIUM))
            .child(div().flex().flex_col().items_start().gap(space(1.)).children(boxes))
    }

    /// The settings below the fields, in a column `column` design pixels wide.
    pub(super) fn settings(&self, column: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let block = div().flex().flex_col().gap(space(2.)).text_color(cx.palette().content);
        match self.draft.entry() {
            Entry::TapDance(_) => {
                let (state, _) = self.term.as_ref()?;
                let text = cx.t("editor.tapDance.tappingTerm");
                // The column less its padding, the label and the gap.
                let width = (column - 48. - LABEL_WIDTH - 12.).max(80.);
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(space(3.))
                        .child(label(text.clone()).text_color(cx.palette().content))
                        .child(
                            NumberInput::new("td-tapping-term", state, text).align_start().width(rem(width)),
                        )
                        .into_any_element(),
                )
            }
            Entry::Combo(_) => None,
            Entry::KeyOverride(entry) => {
                let this = cx.entity();
                let layers = LayerPicker::new("ko-layers", cx.t("editor.keyOverride.layers"), entry.layers)
                    .horizontal()
                    .on_change(move |layers, _, cx| {
                        this.update(cx, |this, cx| {
                            this.draft.set_layers(layers);
                            this.changed(cx);
                        });
                    });
                Some(
                    block
                        .child(layers)
                        .child(self.mask(
                            "ko-trigger-mods",
                            "editor.keyOverride.triggerMods",
                            entry.trigger_mods,
                            cx,
                        ))
                        .child(self.mask(
                            "ko-negative-mods",
                            "editor.keyOverride.negativeMods",
                            entry.negative_mods,
                            cx,
                        ))
                        .child(self.mask(
                            "ko-suppressed-mods",
                            "editor.keyOverride.suppressedMods",
                            entry.suppressed_mods,
                            cx,
                        ))
                        .child(self.options(
                            "editor.keyOverride.options",
                            &KEY_OVERRIDE_OPTIONS,
                            entry.options,
                            cx,
                        ))
                        .into_any_element(),
                )
            }
            Entry::AltRepeatKey(entry) => {
                let mods =
                    self.mask("ar-allowed-mods", "editor.altRepeatKey.allowedMods", entry.allowed_mods, cx);
                let options =
                    self.options("editor.altRepeatKey.options", &ALT_REPEAT_KEY_OPTIONS, entry.options, cx);
                Some(block.child(mods).child(options).into_any_element())
            }
        }
    }
}
