// SPDX-License-Identifier: GPL-2.0-or-later
//! Notices as a list, in the Notification tab (SettingsNotificationTab.tsx)
//! and in the startup window (NotificationModal.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, FontWeight, IntoElement, Role, SharedString, TestSupportExt as _, div};

use super::Notice;
use crate::components::RemStyled as _;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS_MD, TEXT_SM, TEXT_XS, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The two looks of the list.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::settings) enum ListStyle {
    Tab,
    Window,
}

/// The text of a kind of notice, or the kind itself when there is none.
fn kind_text(kind: &str, cx: &App) -> SharedString {
    let key = format!("notification.type.{kind}");
    let text = cx.t(&key);
    if text.as_ref() == key { SharedString::from(kind.to_owned()) } else { text }
}

pub(in crate::settings) fn notice_list(notices: &[Notice], style: ListStyle, cx: &App) -> Vec<AnyElement> {
    let palette = cx.palette();
    let tab = style == ListStyle::Tab;
    notices
        .iter()
        .enumerate()
        .map(|(index, notice)| {
            let part = |name: &str, text: SharedString| {
                div()
                    .id(SharedString::from(format!("notice-{index}-{name}")))
                    .role(Role::Label)
                    .aria_label(text.clone())
                    .child(text)
                    .test_support()
            };
            let title = part("title", notice.title.clone().into()).font_weight(FontWeight::MEDIUM);
            let title = if tab {
                title.text_size(TEXT_SM).line_height(LINE_SM).text_color(palette.content)
            } else {
                title.text_color(palette.content)
            };
            let kind = part("kind", kind_text(&notice.kind, cx))
                .px(space(2.))
                .py(space(0.5))
                .rounded_full()
                .bg(with_alpha(palette.accent, 0.15))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.accent);
            // Line breaks are kept (`whitespace-pre-line`).
            let lines = notice.body.split('\n').map(|line| {
                let line = if line.is_empty() { " " } else { line };
                div().child(SharedString::from(line.to_owned()))
            });
            let body = div()
                .id(SharedString::from(format!("notice-{index}-body")))
                .role(Role::Label)
                .aria_label(SharedString::from(notice.body.clone()))
                .test_support()
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .text_color(palette.content_secondary)
                .children(lines);
            let date = part("date", notice.date.clone().into())
                .mt(space(2.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(if tab { palette.content_muted } else { palette.content });
            div()
                .flex()
                .flex_col()
                .p(space(4.))
                .rounded(RADIUS_MD)
                .border_rem(1.)
                .border_color(if tab { palette.edge } else { palette.surface_dim })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(space(2.))
                        .mb(space(2.))
                        .child(title)
                        .child(kind),
                )
                .child(body)
                .child(date)
                .into_any_element()
        })
        .collect()
}
