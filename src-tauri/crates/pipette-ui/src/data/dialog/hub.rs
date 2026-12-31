// SPDX-License-Identifier: GPL-2.0-or-later
//! The account's posts of one keyboard (the Hub page of DataModal.tsx,
//! HubPostRow of hub-post-shared.tsx): renamed, opened and deleted after a
//! confirmation.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, IntoElement, SharedString, TestSupportExt as _, div};

use super::favorites::{card, rename_input, row_button};
use super::{Confirming, DataDialog, DataRequest, HubPost};
use crate::i18n::Translate as _;
use crate::metrics::space;
use crate::rows::{text_sm, text_xs, with_text};
use crate::state::hub::page_address;
use crate::theme::ActivePalette as _;

type Cx<'a> = Context<'a, DataDialog>;

fn actions(this: &DataDialog, origin: &str, post: &HubPost, cx: &mut Cx) -> Vec<AnyElement> {
    let id = post.id.clone();
    let part = |name: &str| format!("hub-{name}-{}", post.id);
    let busy = this.busy();
    if this.page.confirming == Some(Confirming::Entry(id.clone())) {
        let confirm = row_button(part("confirm-delete"), cx.t("common.confirmDelete"), true)
            .disabled(busy)
            .on_click(DataDialog::click(cx, move |this, _, cx| {
                this.ask(DataRequest::DeletePost(id.clone()), cx);
            }));
        let cancel = row_button(part("cancel-delete"), cx.t("common.cancel"), false)
            .disabled(busy)
            .on_click(DataDialog::click(cx, |this, _, _| this.page.confirming = None));
        return vec![confirm.into_any_element(), cancel.into_any_element()];
    }
    let mut buttons = Vec::new();
    if !origin.is_empty() {
        let address = page_address(origin, "post", &post.id);
        let open = row_button(part("open"), cx.t("hub.openInBrowser"), false)
            .disabled(busy)
            .on_click(move |_, _, cx| cx.open_url(&address));
        buttons.push(open.into_any_element());
    }
    let delete = row_button(part("delete"), cx.t("layoutStore.delete"), true).disabled(busy).on_click(
        DataDialog::click(cx, move |this, _, _| {
            this.page.confirming = Some(Confirming::Entry(id.clone()));
            this.page.rename = None;
            this.page.post_error = None;
        }),
    );
    buttons.push(delete.into_any_element());
    buttons
}

fn row(this: &DataDialog, origin: &str, post: &HubPost, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let title =
        rename_input(this, &post.id, "hub-rename-input", "hub.pipetteHub", false, cx).unwrap_or_else(|| {
            let (id, before) = (post.id.clone(), post.title.clone());
            with_text(
                text_sm().id(SharedString::from(format!("hub-title-{}", post.id))),
                post.title.clone().into(),
            )
            .test_support()
            .truncate()
            .cursor_pointer()
            .text_color(palette.content)
            .on_click(DataDialog::click(cx, move |this, window, cx| {
                this.page.confirming = None;
                this.page.post_error = None;
                this.start_rename(id.clone(), before.clone(), window, cx);
            }))
            .into_any_element()
        });
    let about = SharedString::from(format!("{} \u{b7} {}", post.keyboard, post.date));
    let error = this.page.post_error.as_ref().filter(|(failed, _)| *failed == post.id).map(|(_, key)| {
        with_text(text_xs().id(SharedString::from(format!("hub-error-{}", post.id))), cx.t(key))
            .test_support()
            .mt(space(1.))
            .text_color(palette.danger)
    });
    let line = card(cx)
        .flex_row()
        .items_center()
        .justify_between()
        .px(space(3.))
        .py(space(2.))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(title)
                .child(text_xs().truncate().text_color(palette.content_muted).child(about)),
        )
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(space(1.))
                .ml(space(2.))
                .children(actions(this, origin, post, cx)),
        );
    div()
        .id(SharedString::from(format!("hub-post-{}", post.id)))
        .test_support()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .child(line)
        .children(error)
        .into_any_element()
}

pub(super) fn view(this: &DataDialog, keyboard: &str, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let hub = this.props.hub_posts.as_ref();
    let posts: Vec<&HubPost> =
        hub.iter().flat_map(|hub| &hub.posts).filter(|post| post.keyboard == keyboard).collect();
    if posts.is_empty() {
        return with_text(text_sm().id("hub-no-posts"), cx.t("hub.noPosts"))
            .test_support()
            .text_color(palette.content_muted)
            .into_any_element();
    }
    let origin = hub.map(|hub| hub.origin.as_str()).unwrap_or_default();
    div()
        .id("hub-post-list")
        .test_support()
        .flex()
        .flex_col()
        .gap(space(1.))
        .children(posts.into_iter().map(|post| row(this, origin, post, cx)))
        .into_any_element()
}
