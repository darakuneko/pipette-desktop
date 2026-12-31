// SPDX-License-Identifier: GPL-2.0-or-later
//! A kind's saved favorites (FavoriteTabContent.tsx).

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::Escape;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, IntoElement, SharedString, TestSupportExt as _, Window, div,
};

use super::{Confirming, Content, DataDialog, DataEvent, DataRequest, FavoriteRow, PostAsk, Shown};
use crate::components::{Button, ButtonVariant, NameInput, RemStyled as _};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_SM, RADIUS_LG, TEXT_SM, space};
use crate::picker::entries::EntryKind;
use crate::rows::{text_sm, text_xs, with_text};
use crate::screens::post_row::{PostRowEvent, post_row};
use crate::theme::{ActivePalette as _, color::with_alpha};

type Cx<'a> = Context<'a, DataDialog>;

/// A small text button of a saved entry's row (`ACTION_BTN`, `DELETE_BTN`).
pub(super) fn row_button(id: String, text: SharedString, danger: bool) -> Button {
    let variant = if danger { ButtonVariant::RowDanger } else { ButtonVariant::RowPlain };
    Button::new(SharedString::from(id), text).variant(variant)
}

/// The card of a saved entry.
pub(super) fn card(cx: &mut Cx) -> gpui_kit::Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .p(space(3.))
        .rounded(RADIUS_LG)
        .border_rem(1.)
        .border_color(palette.edge)
        .bg(with_alpha(palette.surface, 0.2))
}

/// The two-step Delete of a saved entry.
pub(super) fn delete_buttons(
    this: &DataDialog,
    prefix: &'static str,
    id: &str,
    request: Option<DataRequest>,
    cx: &mut Cx,
) -> Vec<Button> {
    let entry = id.to_owned();
    if this.page.confirming == Some(Confirming::Entry(entry.clone())) {
        let confirm = row_button(format!("{prefix}-delete-confirm-{id}"), cx.t("common.confirmDelete"), true)
            .disabled(request.is_none() || this.busy())
            .on_click(DataDialog::click(cx, move |this, _, cx| {
                if let Some(request) = &request {
                    this.page.confirming = None;
                    this.ask(request.clone(), cx);
                }
            }));
        let cancel = row_button(format!("{prefix}-delete-cancel-{id}"), cx.t("common.cancel"), false)
            .on_click(DataDialog::click(cx, |this, _, _| this.page.confirming = None));
        return vec![confirm, cancel];
    }
    let text = if prefix == "data-modal-fav" { "favoriteStore.delete" } else { "layoutStore.delete" };
    vec![
        row_button(format!("{prefix}-delete-btn-{id}"), cx.t(text), true)
            .on_click(DataDialog::click(cx, move |this, _, _| {
                this.page.confirming = Some(Confirming::Entry(entry.clone()))
            })),
    ]
}

/// The field the row `id` is renamed in, while it is; its element id is
/// `{prefix}-{id}` and its name `label`.
pub(super) fn rename_input(
    this: &DataDialog,
    id: &str,
    prefix: &str,
    label: &str,
    bold: bool,
    cx: &mut Cx,
) -> Option<AnyElement> {
    let rename = this.page.rename.as_ref().filter(|rename| rename.id == id)?;
    let mut input = NameInput::new(SharedString::from(format!("{prefix}-{id}")), &rename.input, cx.t(label));
    if bold {
        input = input.bold();
    }
    let entity = cx.entity();
    let input = div()
        // Escape gives the edit up and leaves the window open.
        .capture_action(move |_: &Escape, _, cx| {
            cx.stop_propagation();
            entity.update(cx, |this, cx| {
                this.page.rename = None;
                cx.notify();
            });
        })
        .child(input);
    Some(input.into_any_element())
}

fn name(this: &DataDialog, row: &FavoriteRow, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    if let Some(input) =
        rename_input(this, &row.id, "data-modal-fav-rename-input", "favoriteStore.title", true, cx)
    {
        return input;
    }
    let label: SharedString =
        if row.label.is_empty() { cx.t("common.noLabel") } else { row.label.clone().into() };
    let (id, before) = (row.id.clone(), row.label.clone());
    div()
        .id(SharedString::from(format!("data-modal-fav-entry-label-{}", row.id)))
        .role(gpui_kit::Role::Label)
        .aria_label(label.clone())
        .test_support()
        .truncate()
        .cursor_pointer()
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.content)
        .on_click(DataDialog::click(cx, move |this, window, cx| {
            this.start_rename(id.clone(), before.clone(), window, cx);
        }))
        .child(label)
        .into_any_element()
}

fn entry(this: &DataDialog, kind: EntryKind, row: &FavoriteRow, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let delete = DataRequest::DeleteFavorite { kind, id: row.id.clone() };
    let export = DataRequest::ExportFavorite { kind, id: row.id.clone() };
    let export = row_button(
        format!("data-modal-fav-export-entry-btn-{}", row.id),
        cx.t("favoriteStore.export"),
        false,
    )
    .disabled(this.busy())
    .on_click(DataDialog::click(cx, move |this, _, cx| this.ask(export.clone(), cx)));
    card(cx)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .mb(space(1.))
                .child(div().min_w_0().flex_1().child(name(this, row, cx)))
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(space(0.5))
                        .ml(space(2.))
                        .children(delete_buttons(this, "data-modal-fav", &row.id, Some(delete), cx)),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    text_xs()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(palette.content_muted)
                        .child(SharedString::from(row.date.clone())),
                )
                .child(export),
        )
        .children(hub_row(this, kind, row, cx))
        .into_any_element()
}

/// The row of a favorite's post, while the Hub is ready.
fn hub_row(this: &DataDialog, kind: EntryKind, row: &FavoriteRow, cx: &mut Cx) -> Option<AnyElement> {
    let hub = this.props.hub.as_ref()?;
    let confirming = this.page.confirming == Some(Confirming::Removal(row.id.clone()));
    let (id, entity) = (row.id.clone(), cx.entity());
    let on = move |event: PostRowEvent, _: &mut Window, cx: &mut App| {
        entity.update(cx, |this, cx| {
            let ask = |ask| DataEvent::FavoritePost { kind, id: id.clone(), ask };
            match event {
                PostRowEvent::AskRemove => this.page.confirming = Some(Confirming::Removal(id.clone())),
                PostRowEvent::Keep => this.page.confirming = None,
                PostRowEvent::Remove => {
                    this.page.confirming = None;
                    cx.emit(ask(PostAsk::Remove));
                }
                PostRowEvent::Upload => cx.emit(ask(PostAsk::Upload)),
                PostRowEvent::Update => cx.emit(ask(PostAsk::Update)),
            }
            cx.notify();
        });
    };
    Some(post_row(&row.id, row.link.as_ref(), hub, confirming, on, cx))
}

fn footer(this: &DataDialog, kind: EntryKind, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let result = this.page.imported.map(|(imported, skipped)| {
        let args = Args::new().with("imported", imported as f64).with("skipped", skipped as f64);
        let key = if imported == 0 {
            "favoriteStore.importEmpty"
        } else if skipped > 0 {
            "favoriteStore.importPartial"
        } else {
            "favoriteStore.importSuccess"
        };
        with_text(text_sm().id("data-modal-fav-import-result"), cx.t_args(key, &args))
            .test_support()
            .text_color(palette.accent)
    });
    let error = this.page.error.as_ref().map(|error| {
        with_text(text_sm().id("data-modal-fav-error"), cx.t(error)).test_support().text_color(palette.danger)
    });
    let busy = this.busy();
    let button = |id: &'static str, key: &str, request: DataRequest, cx: &mut Cx| {
        Button::new(id, cx.t(key))
            .variant(ButtonVariant::FileAction)
            .disabled(busy)
            .on_click(DataDialog::click(cx, move |this, _, cx| this.ask(request.clone(), cx)))
    };
    let import =
        button("data-modal-fav-import-btn", "favoriteStore.import", DataRequest::ImportFavorites(kind), cx);
    let export = button(
        "data-modal-fav-export-all-btn",
        "favoriteStore.exportAll",
        DataRequest::ExportFavorites(kind),
        cx,
    );
    div()
        .flex()
        .items_center()
        .gap(space(2.))
        .mt(space(4.))
        .pt(space(3.))
        .border_top_rem(1.)
        .border_color(palette.edge)
        .children(result)
        .children(error)
        .child(div().flex().ml_auto().items_center().gap(space(2.)).child(import).child(export))
        .into_any_element()
}

pub(super) fn view(this: &DataDialog, kind: EntryKind, cx: &mut Cx) -> Shown {
    let palette = cx.palette();
    let entries = match &this.props.content {
        Content::Favorites { kind: have, entries } if *have == kind => Some(entries),
        _ => None,
    };
    let body = match entries {
        None => text_sm()
            .text_center()
            .py(space(4.))
            .text_color(palette.content_muted)
            .child(cx.t("common.loading")),
        Some(entries) if entries.is_empty() => div().child(
            with_text(text_sm().id("data-modal-fav-empty"), cx.t("favoriteStore.noSaved"))
                .test_support()
                .text_center()
                .py(space(4.))
                .text_color(palette.content_muted),
        ),
        Some(entries) => div()
            .flex()
            .flex_col()
            .gap(space(1.5))
            .children(entries.iter().map(|row| entry(this, kind, row, cx))),
    };
    Shown { head: None, body: Some(body.into_any_element()), footer: Some(footer(this, kind, cx)) }
}
