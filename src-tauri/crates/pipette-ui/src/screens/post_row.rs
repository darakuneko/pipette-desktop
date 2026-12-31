// SPDX-License-Identifier: GPL-2.0-or-later
//! What a saved favorite's card shows of its Hub post
//! (FavoriteHubActions.tsx), in the favorites column and in the Data window.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, FontWeight, IntoElement, SharedString, TestSupportExt as _, Window, div};
use pipette_stats::LocalZone;

use crate::components::{Button, ButtonVariant, RemStyled as _};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_XS, TEXT_XS, space};
use crate::state::hub::favorites::HubRows;
use crate::state::hub::replace::HubLink;
use crate::state::packs::Message;
use crate::theme::ActivePalette as _;

/// What was asked on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PostRowEvent {
    Upload,
    Update,
    AskRemove,
    Remove,
    Keep,
}

/// The day of `text`, a time as the Hub writes it, here.
fn day(text: &str) -> String {
    let zone = LocalZone::system();
    zone.parts(zone.date_parse(text))
        .map_or_else(|| text.to_owned(), |p| format!("{}-{:02}-{:02}", p.year, p.month, p.day))
}

/// The row under the favorite `entry`, which links `link`. `confirming` is
/// whether its Remove waits for the second press.
pub(crate) fn post_row(
    entry: &str,
    link: Option<&HubLink>,
    hub: &HubRows,
    confirming: bool,
    on: impl Fn(PostRowEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let palette = cx.palette();
    let on = Rc::new(on);
    let id = |part: &str| SharedString::from(format!("fav-hub-{part}-{entry}"));
    let button = |part: &str, text: SharedString, event: PostRowEvent| {
        let on = Rc::clone(&on);
        Button::new(id(part), text)
            .variant(ButtonVariant::HubRow)
            .on_click(move |_, window, cx| on(event, window, cx))
    };
    let busy = hub.busy.is_some();
    let uploading = hub.busy.as_deref() == Some(entry);
    let (badge, address) = match link {
        Some(HubLink::Private(private)) => {
            let address = (!private.url.is_empty()).then(|| format!("{}{}", hub.origin, private.url));
            ("hub.private.badgePrivate", address)
        }
        Some(HubLink::Public(post)) => ("hub.private.badgePublic", Some(hub.page(post))),
        None => ("hub.pipetteHub", None),
    };
    let mut buttons: Vec<AnyElement> = Vec::new();
    if uploading {
        // Said below instead.
    } else if link.is_some() && confirming {
        buttons.push(
            button("remove-confirm", cx.t("hub.confirmRemove"), PostRowEvent::Remove)
                .disabled(busy)
                .into_any_element(),
        );
        buttons.push(button("remove-cancel", cx.t("common.cancel"), PostRowEvent::Keep).into_any_element());
    } else if link.is_some() {
        if let Some(address) = address {
            buttons.push(
                Button::new(id("share-link"), cx.t("hub.openInBrowser"))
                    .variant(ButtonVariant::HubRow)
                    .on_click(move |_, _, cx| cx.open_url(&address))
                    .into_any_element(),
            );
        }
        if hub.can_write {
            buttons.push(
                button("update-btn", cx.t("hub.updateOnHub"), PostRowEvent::Update)
                    .disabled(busy)
                    .into_any_element(),
            );
        }
        buttons.push(
            button("remove-btn", cx.t("hub.removeFromHub"), PostRowEvent::AskRemove)
                .disabled(busy)
                .into_any_element(),
        );
    } else if hub.can_write {
        buttons.push(
            button("upload-btn", cx.t("hub.uploadToHub"), PostRowEvent::Upload)
                .disabled(busy)
                .into_any_element(),
        );
    }
    let line = |part: &str, text: SharedString| {
        div()
            .id(id(part))
            .role(gpui_kit::Role::Status)
            .aria_label(text.clone())
            .test_support()
            .mt(space(1.))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .child(text)
    };
    let expiry = match link {
        Some(HubLink::Private(private)) => Some(match private.expires_at.as_deref() {
            Some(at) if !at.is_empty() => {
                cx.t_args("hub.private.expiresAt", &Args::new().with("date", day(at).as_str()))
            }
            _ => cx.t("hub.private.noExpiry"),
        }),
        _ => None,
    };
    let result = hub.result.as_ref().filter(|result| result.entry == entry).map(|result| {
        let text = match &result.message {
            Message::Key(key) => cx.t(key),
            Message::Text(text) => text.clone().into(),
        };
        let color = if result.failed { palette.danger } else { palette.accent };
        line("result", text).font_weight(FontWeight::MEDIUM).text_color(color)
    });
    let badge = cx.t(badge);
    div()
        .id(id("actions"))
        .test_support()
        .flex()
        .flex_col()
        .mt(space(1.5))
        .pt(space(1.5))
        .border_top_rem(1.)
        .border_color(palette.edge)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id(id("badge"))
                        .role(gpui_kit::Role::Label)
                        .aria_label(badge.clone())
                        .test_support()
                        .text_size(TEXT_XS)
                        .line_height(LINE_XS)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.accent)
                        .child(badge),
                )
                .child(div().flex().gap(space(1.)).children(buttons)),
        )
        .children(expiry.map(|text| line("expiry", text).text_color(palette.content_muted)))
        .children((!hub.can_write).then(|| {
            line("needs-display-name", cx.t("hub.needsDisplayName")).text_color(palette.content_muted)
        }))
        .children(uploading.then(|| line("uploading", cx.t("hub.uploading")).text_color(palette.accent)))
        .children(result)
        .into_any_element()
}
