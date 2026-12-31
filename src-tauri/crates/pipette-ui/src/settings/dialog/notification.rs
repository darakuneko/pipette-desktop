// SPDX-License-Identifier: GPL-2.0-or-later
//! The Notification tab (SettingsNotificationTab.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, IntoElement, TestSupportExt as _, div};

use super::super::notices::{ListStyle, notice_list};
use super::parts::{text_sm, with_text};
use super::{Notices, SettingsDialog};
use crate::i18n::Translate as _;
use crate::metrics::space;
use crate::theme::ActivePalette as _;

pub(super) fn view(this: &SettingsDialog, cx: &mut Context<SettingsDialog>) -> AnyElement {
    let muted = cx.palette().content_muted;
    let message = |id: &'static str, key: &str| {
        with_text(text_sm().id(id), cx.t(key)).text_color(muted).test_support().into_any_element()
    };
    let content = match &this.props.notices {
        Notices::Loading => message("notification-loading", "common.loading"),
        Notices::Loaded(notices) if notices.is_empty() => message("notification-empty", "notification.empty"),
        Notices::Loaded(notices) => div()
            .flex()
            .flex_col()
            .gap(space(4.))
            .children(notice_list(notices, ListStyle::Tab, cx))
            .into_any_element(),
    };
    div()
        .id("notification-tab-content")
        .test_support()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .pt(space(4.))
        .child(content)
        .into_any_element()
}
