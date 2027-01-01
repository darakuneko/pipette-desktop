// SPDX-License-Identifier: GPL-2.0-or-later
//! What the lighting dialog shows: a section for each lighting the keyboard
//! has, with its rows, then Revert and Save.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::Escape;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, IntoElement, Render, SharedString, TestSupportExt as _, WeakEntity,
    Window, div,
};
use pipette_session::LightingChange;

use super::{Bar, Closed, LightingDialog, effects};
use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, Checkbox, ConfirmButton, IconButton, Modal, Select, SelectOptions, Slider,
    TextInput,
};
use crate::i18n::Translate as _;
use crate::metrics::{
    LINE_BASE, LINE_LG, LINE_SM, LINE_XS, MODAL_APP, TEXT_BASE, TEXT_LG, TEXT_SM, TEXT_XS, rem, space,
};
use crate::theme::ActivePalette as _;

impl LightingDialog {
    fn slider(&self, bar: Bar, key: &str, id: &'static str, cx: &App) -> AnyElement {
        let Some((_, state)) = self.sliders.iter().find(|(b, _)| *b == bar) else {
            return div().into_any_element();
        };
        let label = cx.t(key);
        row(label.clone())
            .child(Slider::new(id, state, label))
            .child(
                div()
                    .w(space(10.))
                    .flex_shrink_0()
                    .text_right()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .child(bar.value(&self.shown).to_string()),
            )
            .into_any_element()
    }

    fn effect(
        &self,
        id: &'static str,
        options: &SelectOptions,
        value: u16,
        change: fn(u16) -> LightingChange,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = cx.t("editor.lighting.effect");
        let this: WeakEntity<Self> = cx.entity().downgrade();
        let select = Select::new(id, label.clone(), options.clone(), value.to_string()).on_change(
            move |chosen, window, cx| {
                if let Ok(value) = chosen.parse() {
                    this.update(cx, |this, cx| this.write_all([change(value)], window, cx)).ok();
                }
            },
        );
        row(label).child(div().flex_1().min_w_0().child(select)).into_any_element()
    }

    fn color_rows(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(color) = self.color() else { return div().into_any_element() };
        let picker = self.picker(color, cx);
        row(cx.t("editor.lighting.colorPicker.label")).items_start().child(picker).into_any_element()
    }

    fn hex_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = cx.t("editor.lighting.hex");
        let cancel = cx.listener(|this: &mut Self, _: &Escape, window, cx| {
            cx.stop_propagation();
            this.cancel_hex(window, cx);
        });
        row(label.clone())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space(1.))
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(div().text_color(cx.palette().content_muted).child("#"))
                    .child(
                        div()
                            .w(space(18.))
                            .capture_action(cancel)
                            .child(TextInput::new("hex-input", &self.hex, label).compact()),
                    ),
            )
            .into_any_element()
    }

    fn sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let count =
            usize::from(self.has.backlight) + usize::from(self.has.rgblight) + usize::from(self.has.vialrgb);
        let section = |title: &str, cx: &App| {
            let section = div().flex().flex_col().gap(space(3.));
            if count < 2 {
                return section;
            }
            section.child(
                div()
                    .text_size(TEXT_BASE)
                    .line_height(LINE_BASE)
                    .font_weight(FontWeight::MEDIUM)
                    .child(cx.t(title)),
            )
        };
        let mut sections = Vec::new();
        if self.has.backlight {
            let label = cx.t("editor.lighting.breathing");
            let this = cx.entity().downgrade();
            let breathing =
                Checkbox::new("backlight-breathing", label.clone(), self.shown.backlight_effect == 1)
                    .hide_label()
                    .on_change(move |on, _, cx| {
                        let change = LightingChange::BacklightEffect(u8::from(on));
                        this.update(cx, |this, cx| this.write(change, cx)).ok();
                    });
            sections.push(
                section("editor.lighting.backlight", cx)
                    .child(self.slider(
                        Bar::Backlight,
                        "editor.lighting.brightness",
                        "backlight-brightness",
                        cx,
                    ))
                    .child(row(label).child(breathing))
                    .into_any_element(),
            );
        }
        if self.has.rgblight {
            let effect = self.shown.rgblight_effect;
            let colored = effects::RGBLIGHT.get(usize::from(effect)).is_some_and(|&(_, has_color)| has_color);
            let mut part = section("editor.lighting.rgblight", cx)
                .child(self.effect(
                    "rgblight-effect",
                    &self.rgblight_effects,
                    u16::from(effect),
                    // The list holds effect numbers of one byte.
                    |value| LightingChange::RgblightEffect(u8::try_from(value).unwrap_or_default()),
                    cx,
                ))
                .child(self.slider(Bar::RgblightSpeed, "editor.lighting.speed", "rgblight-speed", cx));
            if colored {
                part = part
                    .child(self.color_rows(cx))
                    .child(self.slider(
                        Bar::RgblightBrightness,
                        "editor.lighting.brightness",
                        "rgblight-brightness",
                        cx,
                    ))
                    .child(self.hex_row(cx));
            }
            sections.push(part.into_any_element());
        }
        if self.has.vialrgb {
            let effect = self.effect(
                "vialrgb-effect",
                &self.vialrgb_effects,
                self.shown.vialrgb_mode,
                LightingChange::VialRgbMode,
                cx,
            );
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(space(3.))
                    .child(effect)
                    .child(self.slider(Bar::VialRgbSpeed, "editor.lighting.speed", "vialrgb-speed", cx))
                    .child(self.color_rows(cx))
                    .child(self.slider(
                        Bar::VialRgbBrightness,
                        "editor.lighting.brightness",
                        "vialrgb-brightness",
                        cx,
                    ))
                    .child(self.hex_row(cx))
                    .into_any_element(),
            );
        }
        sections
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let revert = self.dirty().then(|| {
            ConfirmButton::new(
                "lighting-revert",
                cx.t("common.revert"),
                cx.t("common.confirmRevert"),
                self.revert.confirming,
            )
            .on_click(move |_, window, cx| {
                this.update(cx, |this, cx| this.press_revert(window, cx));
            })
        });
        let save = Button::new("lighting-save", cx.t("common.save"))
            .variant(ButtonVariant::Primary)
            .disabled(!self.dirty())
            .on_click(cx.listener(|this, _, _, cx| this.save(cx)));
        div().flex().items_center().justify_end().gap(space(2.)).children(revert).child(save)
    }
}

/// A row of the form: its label, then the control.
fn row(label: SharedString) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap(space(3.))
        .child(div().min_w(rem(100.)).flex_shrink_0().text_size(TEXT_SM).line_height(LINE_SM).child(label))
}

fn close(this: &WeakEntity<LightingDialog>, cx: &mut App) {
    this.update(cx, |_, cx| cx.emit(Closed)).ok();
}

impl Render for LightingDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = cx.t("editor.lighting.title");
        let this = cx.entity().downgrade();
        let dismiss = this.clone();
        let header = div()
            .mb(space(4.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(TEXT_LG)
                    .line_height(LINE_LG)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.clone()),
            )
            .child(
                IconButton::new("lighting-modal-close", IconName::X, cx.t("common.close"))
                    .on_click(move |_, _, cx| close(&this, cx)),
            );
        let sections = self.sections(cx);
        let footer = self.footer(cx);
        Modal::new("lighting-modal", title)
            .width(MODAL_APP)
            .p(space(6.))
            .on_close(move |_, cx| close(&dismiss, cx))
            .child(header)
            .child(
                div()
                    .id("editor-lighting")
                    .test_support()
                    .flex()
                    .flex_col()
                    .max_w(rem(448.))
                    .gap(space(6.))
                    .children(sections)
                    .child(footer),
            )
    }
}
