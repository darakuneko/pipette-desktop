// SPDX-License-Identifier: GPL-2.0-or-later
//! What the window shows while the quit writes what is left.

use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, Role, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, div,
};

use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, TEXT_SM};
use crate::theme::ActivePalette as _;

pub(super) fn quitting(cx: &App) -> impl IntoElement + use<> {
    let text = cx.t("common.saving");
    div()
        .id("quitting")
        .test_support()
        .role(Role::Status)
        .aria_label(text.clone())
        .flex_1()
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(cx.palette().surface)
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .text_color(cx.palette().content_muted)
        .child(text)
}
