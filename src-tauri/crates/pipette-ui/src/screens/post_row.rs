// SPDX-License-Identifier: GPL-2.0-or-later
//! What a saved entry's card shows of its Hub post: a favorite's
//! (FavoriteHubActions.tsx), in the favorites column and in the Data window,
//! and a layout's (LayoutStoreHubActions.tsx), in the Save tab and the Data
//! window.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, FontWeight, IntoElement, Rgba, SharedString, Stateful, TestSupportExt as _, Window,
    div,
};
use pipette_stats::LocalZone;

use crate::components::{Button, ButtonVariant, RemStyled as _};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_XS, TEXT_XS, space};
use crate::state::hub::favorites::HubRows;
use crate::state::hub::page_address;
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

/// The small line under a row's buttons, `id` being its element id.
fn line(id: SharedString, text: SharedString, color: Rgba, weight: FontWeight) -> AnyElement {
    div()
        .id(id)
        .role(gpui_kit::Role::Status)
        .aria_label(text.clone())
        .test_support()
        .mt(space(1.))
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .font_weight(weight)
        .text_color(color)
        .child(text)
        .into_any_element()
}

/// When the private post's link ends, as the line under the buttons says it.
fn expiry(link: Option<&HubLink>, cx: &App) -> Option<SharedString> {
    let Some(HubLink::Private(private)) = link else { return None };
    Some(match private.expires_at.as_deref() {
        Some(at) if !at.is_empty() => {
            cx.t_args("hub.private.expiresAt", &Args::new().with("date", day(at).as_str()))
        }
        _ => cx.t("hub.private.noExpiry"),
    })
}

/// The kind of post a row is of, and the address of the one it links.
fn shown_post(link: Option<&HubLink>, origin: &str) -> (&'static str, Option<String>) {
    match link {
        Some(HubLink::Private(private)) => {
            let address =
                (!private.url.is_empty() && !origin.is_empty()).then(|| format!("{origin}{}", private.url));
            ("hub.private.badgePrivate", address)
        }
        Some(HubLink::Public(post)) => {
            let address = (!origin.is_empty()).then(|| page_address(origin, "post", post));
            ("hub.private.badgePublic", address)
        }
        None => ("hub.pipetteHub", None),
    }
}

/// The text of the outcome of an action, in its colour.
fn outcome_line(id: SharedString, failed: bool, message: &Message, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let text = match message {
        Message::Key(key) => cx.t(key),
        Message::Text(text) => text.clone().into(),
    };
    let color = if failed { palette.danger } else { palette.accent };
    line(id, text, color, FontWeight::MEDIUM)
}

/// The badge and the buttons, above the rest of a row, under a rule.
fn frame(
    id: SharedString,
    badge_id: SharedString,
    badge: SharedString,
    buttons: Vec<AnyElement>,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    div()
        .id(id)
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
                        .id(badge_id)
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
}

/// The button that opens `address` in the browser.
fn open_button(id: SharedString, address: String, cx: &App) -> AnyElement {
    Button::new(id, cx.t("hub.openInBrowser"))
        .variant(ButtonVariant::HubRow)
        .on_click(move |_, _, cx| cx.open_url(&address))
        .into_any_element()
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
    let (badge, address) = shown_post(link, &hub.origin);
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
            buttons.push(open_button(id("share-link"), address, cx));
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
    let muted = |id, text| line(id, text, palette.content_muted, FontWeight::NORMAL);
    let result = hub.result.as_ref().filter(|result| result.entry == entry);
    frame(id("actions"), id("badge"), cx.t(badge), buttons, cx)
        .test_support()
        .children(expiry(link, cx).map(|text| muted(id("expiry"), text)))
        .children((!hub.can_write).then(|| muted(id("needs-display-name"), cx.t("hub.needsDisplayName"))))
        .children(
            uploading
                .then(|| line(id("uploading"), cx.t("hub.uploading"), palette.accent, FontWeight::NORMAL)),
        )
        .children(result.map(|result| outcome_line(id("result"), result.failed, &result.message, cx)))
        .into_any_element()
}

/// What was asked on a saved layout's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LayoutRowEvent {
    Upload,
    Update,
    AskRemove,
    Remove,
    Keep,
    /// The post of the layout's title is replaced with a new one.
    Reupload(String),
    /// The post of the layout's title is deleted.
    DeleteOrphan(String),
}

/// What the row of a saved layout or condition is drawn from.
pub(crate) struct LayoutRow<'a> {
    /// What the ids of its elements start with.
    pub prefix: &'static str,
    pub entry: &'a str,
    /// The post it shows.
    pub link: Option<&'a HubLink>,
    /// The entry links the post itself, which can then be taken off the Hub.
    pub removable: bool,
    pub origin: &'a str,
    /// Upload and Update are offered.
    pub writes: bool,
    /// The post of the title of a layout that shows none.
    pub orphan: Option<&'a str>,
    /// The layout an action is running on.
    pub busy: Option<&'a str>,
    /// A file is being read or written.
    pub disabled: bool,
    /// Its Remove waits for the second press.
    pub confirming: bool,
    /// Whether the last action on it failed, and what it says.
    pub result: Option<(bool, &'a Message)>,
    /// Posts cannot be written without a display name.
    pub needs_name: bool,
}

/// The row under a saved layout or condition.
pub(crate) fn layout_post_row(
    row: LayoutRow<'_>,
    on: impl Fn(LayoutRowEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let palette = cx.palette();
    let on = Rc::new(on);
    let (prefix, entry) = (row.prefix, row.entry);
    let id = |part: &str| SharedString::from(format!("{prefix}-{part}-{entry}"));
    let button = |part: &str, text: SharedString, event: LayoutRowEvent| {
        let on = Rc::clone(&on);
        Button::new(id(part), text)
            .variant(ButtonVariant::HubRow)
            .on_click(move |_, window, cx| on(event.clone(), window, cx))
    };
    let disabled = row.busy.is_some() || row.disabled;
    let uploading = row.busy == Some(entry);
    let working = |key: &str, at_work: &str| if uploading { cx.t(at_work) } else { cx.t(key) };
    let (badge, address) = shown_post(row.link, row.origin);
    let mut buttons: Vec<AnyElement> = Vec::new();
    if let Some(address) = address {
        buttons.push(open_button(id("share-link"), address, cx));
    }
    if row.link.is_some() && row.removable && row.confirming {
        // The question is asked in text buttons (`CONFIRM_DELETE_BTN`,
        // `ACTION_BTN`).
        let remove = button("remove-confirm", cx.t("hub.confirmRemove"), LayoutRowEvent::Remove);
        buttons.push(remove.variant(ButtonVariant::RowDanger).into_any_element());
        let keep = button("remove-cancel", cx.t("common.cancel"), LayoutRowEvent::Keep);
        buttons.push(keep.variant(ButtonVariant::RowPlain).into_any_element());
    } else if row.link.is_some() {
        if row.writes {
            let text = working("hub.updateOnHub", "hub.updating");
            let update = button("update", text, LayoutRowEvent::Update);
            buttons.push(update.disabled(disabled).into_any_element());
        }
        if row.removable {
            let remove = button("remove", cx.t("hub.removeFromHub"), LayoutRowEvent::AskRemove);
            buttons.push(remove.disabled(disabled).into_any_element());
        }
    } else if let Some(orphan) = row.orphan {
        if row.writes {
            let text = working("hub.uploadQuestion", "hub.uploading");
            let again = button("reupload", text, LayoutRowEvent::Reupload(orphan.to_owned()));
            buttons.push(again.disabled(disabled).into_any_element());
        }
        let event = LayoutRowEvent::DeleteOrphan(orphan.to_owned());
        let delete = button("delete-orphan", cx.t("hub.deleteFromHub"), event);
        buttons.push(delete.disabled(disabled).into_any_element());
    } else if row.writes {
        let text = working("hub.uploadToHub", "hub.uploading");
        let upload = button("upload", text, LayoutRowEvent::Upload);
        buttons.push(upload.disabled(disabled).into_any_element());
    }
    let muted = |id, text| line(id, text, palette.content_muted, FontWeight::NORMAL);
    frame(id("row"), id("badge"), cx.t(badge), buttons, cx)
        .test_support()
        .children(expiry(row.link, cx).map(|text| muted(id("expiry"), text)))
        .children(row.needs_name.then(|| muted(id("needs-display-name"), cx.t("hub.needsDisplayName"))))
        .children(row.result.map(|(failed, message)| outcome_line(id("result"), failed, message, cx)))
        .into_any_element()
}
