// SPDX-License-Identifier: GPL-2.0-or-later
//! A stored keyboard's saves (KeyboardSavesContent.tsx,
//! LayoutStoreEntry.tsx).

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, IntoElement, SharedString, TestSupportExt as _, Window, div,
};

use super::favorites::{card, delete_buttons};
use super::{Confirming, Content, DataDialog, DataEvent, DataRequest, PostAsk, SaveFormat, SaveRow, Shown};
use crate::components::{Button, ButtonVariant, RemStyled as _};
use crate::data::model::NavPath;
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_SM, TEXT_SM, space};
use crate::rows::{text_sm, text_xs, with_text};
use crate::screens::post_row::{LayoutRow, LayoutRowEvent, layout_post_row};
use crate::theme::ActivePalette as _;

type Cx<'a> = Context<'a, DataDialog>;

fn formats(this: &DataDialog, uid: &str, row: &SaveRow, cx: &mut Cx) -> Vec<Button> {
    let pdf = this.props.features.pdf_export;
    [
        (SaveFormat::Vil, "vil", "layoutStore.exportVil", true),
        (SaveFormat::KeymapC, "keymap-c", "layoutStore.exportKeymapC", true),
        (SaveFormat::Pdf, "pdf", "layoutStore.exportPdf", pdf),
    ]
    .into_iter()
    .map(|(format, name, key, offered)| {
        let request = DataRequest::ExportSave { uid: uid.to_owned(), id: row.id.clone(), format };
        let id = SharedString::from(format!("layout-store-entry-export-{name}-{}", row.id));
        Button::new(id, cx.t(key))
            .variant(ButtonVariant::Format)
            .disabled(!offered || this.busy())
            .on_click(DataDialog::click(cx, move |this, _, cx| this.ask(request.clone(), cx)))
    })
    .collect()
}

fn entry(this: &DataDialog, uid: &str, row: &SaveRow, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let label: SharedString =
        if row.label.is_empty() { cx.t("common.noLabel") } else { row.label.clone().into() };
    let version = row.version.map_or_else(String::new, |version| {
        cx.t_args("layoutStore.versionPrefix", &Args::new().with("version", f64::from(version))).to_string()
    });
    let delete = Some(DataRequest::DeleteSave { uid: uid.to_owned(), id: row.id.clone() });
    let exports = (row.version == Some(2)).then(|| formats(this, uid, row, cx));
    let hub = (row.version == Some(2)).then(|| hub_row(this, uid, row, cx)).flatten();
    card(cx)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .mb(space(1.))
                .child(
                    with_text(
                        div().id(SharedString::from(format!("layout-store-entry-label-{}", row.id))),
                        label,
                    )
                    .test_support()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.content),
                )
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(space(0.5))
                        .ml(space(2.))
                        .children(delete_buttons(this, "layout-store", &row.id, delete, cx)),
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
                        .child(SharedString::from(format!("{version}{}", row.date))),
                )
                .children(exports.map(|buttons| div().flex().gap(space(1.)).children(buttons))),
        )
        .children(hub)
        .into_any_element()
}

/// The row of a save's post, while the Hub is ready.
fn hub_row(this: &DataDialog, uid: &str, row: &SaveRow, cx: &mut Cx) -> Option<AnyElement> {
    let hub = this.props.hub.as_ref()?;
    let Some(NavPath::Keyboard { name, .. }) = &this.path else { return None };
    let (uid, name, id, entity) = (uid.to_owned(), name.clone(), row.id.clone(), cx.entity());
    let drawn = LayoutRow {
        prefix: "layout-store-hub",
        entry: &row.id,
        removable: true,
        link: row.link.as_ref(),
        origin: &hub.origin,
        writes: true,
        orphan: None,
        busy: None,
        disabled: false,
        confirming: this.page.confirming == Some(Confirming::Removal(row.id.clone())),
        result: None,
        needs_name: false,
    };
    let on = move |event: LayoutRowEvent, _: &mut Window, cx: &mut App| {
        entity.update(cx, |this, cx| {
            let ask =
                |ask| DataEvent::LayoutPost { uid: uid.clone(), name: name.clone(), id: id.clone(), ask };
            match event {
                LayoutRowEvent::AskRemove => this.page.confirming = Some(Confirming::Removal(id.clone())),
                LayoutRowEvent::Keep => this.page.confirming = None,
                LayoutRowEvent::Remove => {
                    this.page.confirming = None;
                    cx.emit(ask(PostAsk::Remove));
                }
                LayoutRowEvent::Upload => cx.emit(ask(PostAsk::Upload)),
                LayoutRowEvent::Update => cx.emit(ask(PostAsk::Update)),
                // Not offered here.
                LayoutRowEvent::Reupload(_) | LayoutRowEvent::DeleteOrphan(_) => {}
            }
            cx.notify();
        });
    };
    Some(layout_post_row(drawn, on, cx))
}

/// The two-step Delete All under the saves.
fn footer(this: &DataDialog, uid: &str, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let error = this.page.error.as_ref().map(|error| {
        with_text(text_xs().id("kb-saves-delete-all-error"), cx.t(error))
            .test_support()
            .mb(space(2.))
            .text_color(palette.danger)
    });
    let busy = this.busy();
    let actions: Vec<AnyElement> = if this.page.confirming_all {
        let request = DataRequest::DeleteKeyboard(uid.to_owned());
        let warning =
            text_sm().min_w_0().text_color(palette.danger).child(cx.t("dataModal.deleteAllConfirm"));
        let confirm = Button::new("kb-saves-delete-all-confirm", cx.t("common.confirmDelete"))
            .variant(ButtonVariant::DangerOutline)
            .flex_shrink_0()
            .disabled(busy)
            .on_click(DataDialog::click(cx, move |this, _, cx| this.ask(request.clone(), cx)));
        let cancel = Button::new("kb-saves-delete-all-cancel", cx.t("common.cancel"))
            .flex_shrink_0()
            .disabled(busy)
            .on_click(DataDialog::click(cx, |this, _, _| {
                this.page.confirming_all = false;
                this.page.error = None;
            }));
        vec![warning.into_any_element(), confirm.into_any_element(), cancel.into_any_element()]
    } else {
        vec![
            Button::new("kb-saves-delete-all", cx.t("dataModal.deleteAll"))
                .variant(ButtonVariant::DangerOutline)
                .on_click(DataDialog::click(cx, |this, _, _| this.page.confirming_all = true))
                .into_any_element(),
        ]
    };
    div()
        .flex()
        .flex_col()
        .mt(space(4.))
        .pt(space(3.))
        .border_top_rem(1.)
        .border_color(palette.edge)
        .children(error)
        .child(div().flex().items_center().justify_end().gap(space(2.)).children(actions))
        .into_any_element()
}

pub(super) fn view(this: &DataDialog, uid: &str, cx: &mut Cx) -> Shown {
    let palette = cx.palette();
    let entries = match &this.props.content {
        Content::Saves { uid: have, entries } if have == uid => entries.as_ref(),
        _ => None,
    };
    let Some(entries) = entries else {
        let loading = text_sm()
            .text_center()
            .py(space(4.))
            .text_color(palette.content_muted)
            .child(cx.t("common.loading"));
        return loading.into_any_element().into();
    };
    let body = if entries.is_empty() {
        div().child(
            with_text(text_sm().id("kb-saves-empty"), cx.t("dataModal.noSaves"))
                .test_support()
                .text_center()
                .py(space(4.))
                .text_color(palette.content_muted),
        )
    } else {
        div().flex().flex_col().gap(space(1.5)).children(entries.iter().map(|row| entry(this, uid, row, cx)))
    };
    Shown { head: None, body: Some(body.into_any_element()), footer: Some(footer(this, uid, cx)) }
}
