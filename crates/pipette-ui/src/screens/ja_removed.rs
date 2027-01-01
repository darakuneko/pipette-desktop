// SPDX-License-Identifier: GPL-2.0-or-later
//! The notice, shown until it is dismissed, that the built-in Japanese is now
//! a language pack (JaRemovedBanner.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, FontWeight, IntoElement, Rems, div};
use pipette_js_json::Value;

use crate::components::{Button, ButtonVariant, Modal};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_LG, LINE_SM, TEXT_LG, TEXT_SM, rem, space};
use crate::state::app_state;
use crate::theme::ActivePalette as _;

/// `max-w-md`.
const WIDTH: Rems = rem(448.);

/// The dialog while the app config still holds the notice.
pub(super) fn ja_removed_notice(cx: &App) -> Option<AnyElement> {
    let config = app_state(cx).config.clone();
    if config.read(cx).text("oneShotNotice") != Some("ja-removed") {
        return None;
    }
    let palette = cx.palette();
    let title = cx.t("i18n.jaRemoved.title");
    let dismiss = Button::new("ja-removed-dismiss", cx.t("i18n.jaRemoved.dismiss"))
        .variant(ButtonVariant::Primary)
        .on_click(move |_, _, cx| {
            config.update(cx, |config, cx| config.set("oneShotNotice", Value::Null, cx));
        });
    let modal = Modal::new("ja-removed-banner", title.clone())
        .width(WIDTH)
        .p(space(4.))
        .bg(palette.surface)
        .child(
            div()
                .mb(space(2.))
                .text_size(TEXT_LG)
                .line_height(LINE_LG)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .mb(space(4.))
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .text_color(palette.content_secondary)
                .child(cx.t("i18n.jaRemoved.message")),
        )
        .child(div().flex().justify_end().child(dismiss));
    Some(modal.into_any_element())
}
