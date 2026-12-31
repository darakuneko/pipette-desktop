// SPDX-License-Identifier: GPL-2.0-or-later
//! The rows the Settings and Data windows share: lines of text and the
//! two-step row of ConfirmResetRow.tsx.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, IntoElement, ParentElement, Role, SharedString, Stateful,
    Styled, TestSupportExt as _, Window, div,
};

use crate::components::{Button, ButtonVariant, RemStyled as _, keeping_words};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS, TEXT_SM, TEXT_XS, space};
use crate::theme::ActivePalette as _;

pub(crate) type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

pub(crate) fn text_sm() -> Div {
    div().text_size(TEXT_SM).line_height(LINE_SM)
}

pub(crate) fn text_xs() -> Div {
    div().text_size(TEXT_XS).line_height(LINE_XS)
}

/// `element` showing `text`, which assistive technology reads as its name.
pub(crate) fn with_text(element: Stateful<Div>, text: SharedString) -> Stateful<Div> {
    element.role(Role::Label).aria_label(text.clone()).child(text)
}

/// A row asking twice before it acts.
pub(crate) struct ConfirmRow {
    /// The ids of the row, its trigger, its confirm and its cancel buttons.
    pub ids: [ElementId; 4],
    pub label: AnyElement,
    pub trigger: SharedString,
    pub confirm: SharedString,
    pub warning: Option<SharedString>,
    /// Shown before the trigger, such as a Restore button.
    pub extra: Option<AnyElement>,
    /// In a border, as the rows of a list are.
    pub bordered: bool,
    pub confirming: bool,
    pub busy: bool,
    pub on_trigger: Click,
    pub on_confirm: Click,
    pub on_cancel: Click,
}

impl ConfirmRow {
    pub fn render(self, cx: &App) -> AnyElement {
        let palette = cx.palette();
        let [row, trigger, confirm, cancel] = self.ids;
        let busy = self.busy;
        let actions = if self.confirming {
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap(space(2.))
                .children(
                    self.warning.map(|warning| text_sm().min_w_0().text_color(palette.danger).child(warning)),
                )
                .child(
                    Button::new(confirm, self.confirm)
                        .variant(ButtonVariant::DangerOutline)
                        .disabled(busy)
                        .flex_shrink_0()
                        .on_click(self.on_confirm),
                )
                .child(
                    Button::new(cancel, cx.t("common.cancel"))
                        .disabled(busy)
                        .flex_shrink_0()
                        .on_click(self.on_cancel),
                )
        } else {
            div().flex().flex_shrink_0().items_center().gap(space(2.)).children(self.extra).child(
                Button::new(trigger, self.trigger)
                    .variant(ButtonVariant::DangerOutline)
                    .disabled(busy)
                    .on_click(self.on_trigger),
            )
        };
        div()
            .id(row)
            .test_support()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(2.))
            .when(self.bordered, |this| {
                this.px(space(3.)).py(space(2.)).rounded(RADIUS).border_rem(1.).border_color(palette.edge)
            })
            .child(self.label)
            .child(actions)
            .into_any_element()
    }
}

/// A row's name; a file's name is cut off instead of wrapping.
pub(crate) fn row_label(text: SharedString, truncate: bool, cx: &App) -> AnyElement {
    text_sm()
        .id(SharedString::from(format!("row-label-{text}")))
        .test_support()
        .map(|this| if truncate { this.min_w_0().truncate() } else { keeping_words(this, &text) })
        .text_color(cx.palette().content)
        .child(text)
        .into_any_element()
}
