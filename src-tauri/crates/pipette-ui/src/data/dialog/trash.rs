// SPDX-License-Identifier: GPL-2.0-or-later
//! The copies on Drive that sync stopped reading (TrashContent.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, IntoElement, SharedString, TestSupportExt as _, div};

use super::cloud::{Ask, ids};
use super::{Confirming, Content, DataDialog, DataRequest, TrashRow};
use crate::components::Button;
use crate::i18n::{Args, Translate as _};
use crate::metrics::space;
use crate::rows::{text_sm, text_xs, with_text};
use crate::theme::ActivePalette as _;

type Cx<'a> = Context<'a, DataDialog>;

fn file(this: &DataDialog, row: &TrashRow, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let date = |key: &str, date: &str, cx: &mut Cx| {
        text_xs().text_color(palette.content_muted).child(cx.t_args(key, &Args::new().with("date", date)))
    };
    let label = div()
        .min_w_0()
        .child(text_sm().truncate().text_color(palette.content).child(SharedString::from(row.label.clone())))
        .child(date("sync.trash.updated", &row.updated, cx))
        .child(date("sync.trash.autoDelete", &row.expires, cx))
        .into_any_element();
    let restore = row.restorable.then(|| {
        let request = DataRequest::RestoreTrash(row.id.clone());
        Button::new(SharedString::from(format!("trash-restore-{}", row.id)), cx.t("sync.trash.restore"))
            .disabled(this.busy())
            .on_click(DataDialog::click(cx, move |this, _, cx| this.ask(request.clone(), cx)))
            .into_any_element()
    });
    Ask {
        ids: ids("trash-row-", "trash-delete-", "trash-delete-confirm-", "trash-delete-cancel-", &row.id),
        label,
        trigger: cx.t("common.delete"),
        confirm: cx.t("common.confirmDelete"),
        warning: None,
        extra: restore,
        bordered: true,
        step: Confirming::File(row.id.clone()),
        request: DataRequest::DeleteTrash(row.id.clone()),
    }
    .render(this, cx)
}

pub(super) fn view(this: &DataDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let muted = |id: &'static str, text: SharedString| {
        with_text(text_sm().id(id), text).test_support().text_color(palette.content_muted)
    };
    let (entries, listing_error) = match &this.props.content {
        Content::Trash { entries, error } => (entries.as_ref(), error.clone()),
        _ => (None, None),
    };
    // Nothing is listed and the listing has not failed: it is running.
    if entries.is_none() && listing_error.is_none() {
        return muted("trash-loading", cx.t("sync.scanning")).text_center().py(space(4.)).into_any_element();
    }
    let error = this.page.error.clone().or(listing_error).map(|error| {
        with_text(text_xs().id("trash-error"), cx.t(&error)).test_support().text_color(palette.danger)
    });
    let list: Option<AnyElement> = entries.map(|entries| {
        if entries.is_empty() {
            muted("trash-empty", cx.t("sync.trash.empty")).into_any_element()
        } else {
            let rows = entries.iter().map(|row| file(this, row, cx)).collect::<Vec<_>>();
            div().flex().flex_col().gap(space(1.)).children(rows).into_any_element()
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(space(4.))
        .children(error)
        .child(muted("trash-description", cx.t("sync.trash.description")))
        .children(list)
        .into_any_element()
}
