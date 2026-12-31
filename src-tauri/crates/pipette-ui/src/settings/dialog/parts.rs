// SPDX-License-Identifier: GPL-2.0-or-later
//! The pieces the tabs share: rows, headings and notices.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, ElementId, FontWeight, IntoElement, ParentElement, Rgba, Role, SharedString,
    Stateful, Styled, TestSupportExt as _, div,
};

use crate::assets::IconName;
use crate::components::{Icon, RemStyled as _};
use crate::metrics::{ICON_XS, LINE_XS, RADIUS, RADIUS_LG, TEXT_HEADING_MD, TEXT_XS, space};
pub(super) use crate::rows::{Click, ConfirmRow, row_label, text_sm, text_xs, with_text};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// A setting's row (`ROW_CLASS`).
pub(super) fn row(id: &'static str, cx: &App) -> impl IntoElement + ParentElement + Styled + use<> {
    let palette = cx.palette();
    div()
        .id(id)
        .test_support()
        .flex()
        .items_center()
        .justify_between()
        .gap(space(4.))
        .px(space(4.))
        .py(space(3.))
        .rounded(RADIUS_LG)
        .border_rem(1.)
        .border_color(palette.edge)
        .bg(with_alpha(palette.surface, 0.2))
}

/// The name of a row, medium weight.
pub(super) fn label(text: SharedString, color: Rgba) -> Div {
    text_sm().font_weight(FontWeight::MEDIUM).text_color(color).child(text)
}

/// A part's heading (`text-heading-md font-bold`).
pub(super) fn heading(id: &'static str, text: SharedString, cx: &App) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .mb(space(3.))
        .text_size(TEXT_HEADING_MD)
        .font_weight(FontWeight::BOLD)
        .text_color(cx.palette().content)
        .child(text)
        .into_any_element()
}

/// A line between two parts (`hr.my-4.border-edge`).
pub(super) fn rule(cx: &App) -> Div {
    div().flex_shrink_0().my(space(4.)).h_px().bg(cx.palette().edge)
}

/// A line of small text in `color`.
pub(super) fn note(id: &'static str, text: SharedString, color: Rgba) -> impl IntoElement + Styled + use<> {
    with_text(div().id(id), text).text_size(TEXT_XS).line_height(LINE_XS).text_color(color).test_support()
}

/// A tinted box with `color`'s border; its caller lets the tests see it.
pub(super) fn callout(id: impl Into<ElementId>, color: Rgba) -> Stateful<Div> {
    div()
        .id(id.into())
        .p(space(2.))
        .rounded(RADIUS)
        .border_rem(1.)
        .border_color(with_alpha(color, 0.3))
        .bg(with_alpha(color, 0.1))
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .text_color(color)
}

/// A turning mark before what is running.
pub(super) fn running(id: &'static str, text: SharedString, cx: &App) -> impl IntoElement + use<> {
    let accent = cx.palette().accent;
    callout(id, accent)
        .role(Role::Status)
        .aria_label(text.clone())
        .border_color(with_alpha(accent, 0.5))
        .flex()
        .items_center()
        .gap(space(2.))
        .child(Icon::new(IconName::LoaderCircle).size(ICON_XS).color(accent).spinning())
        .child(text)
        .test_support()
}
