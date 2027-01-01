// SPDX-License-Identifier: GPL-2.0-or-later
//! The app's own data: import, export and resetting its settings
//! (LocalApplicationContent in DataModal.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, IntoElement, SharedString, TestSupportExt as _, div};

use super::{DataDialog, DataRequest};
use crate::components::Button;
use crate::i18n::Translate as _;
use crate::metrics::space;
use crate::rows::{ConfirmRow, text_sm, text_xs, with_text};
use crate::theme::ActivePalette as _;

type Cx<'a> = Context<'a, DataDialog>;

fn outcome(this: &DataDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let part = div().min_w_0();
    let (key, color, message) = match (&this.export_error, &this.data_imported) {
        (Some(message), _) => ("analyze.export.failed", palette.danger, Some(message)),
        (None, Some(Ok(()))) => ("sync.importComplete", palette.accent, None),
        (None, Some(Err(message))) => ("sync.importFailed", palette.danger, Some(message)),
        (None, None) => return part.into_any_element(),
    };
    let detail = message.filter(|message| !message.is_empty()).map(|message| {
        with_text(text_xs().id("local-data-import-error"), message.clone().into())
            .test_support()
            .text_color(palette.content_muted)
    });
    part.child(
        with_text(text_sm().id("local-data-import-result"), cx.t(key)).test_support().text_color(color),
    )
    .children(detail)
    .into_any_element()
}

/// The import or export, during which the window stays.
fn transfer(id: &'static str, key: &str, request: DataRequest, this: &DataDialog, cx: &mut Cx) -> Button {
    Button::new(id, cx.t(key)).disabled(this.moving.is_some()).on_click(DataDialog::click(
        cx,
        move |this, _, cx| {
            if this.moving.is_none() {
                if request == DataRequest::ExportData {
                    this.export_error = None;
                }
                this.moving = Some(this.send(request.clone(), cx));
            }
        },
    ))
}

fn reset(this: &DataDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    ConfirmRow {
        ids: ["app-settings-reset", "app-reset-btn", "app-reset-confirm", "app-reset-cancel"].map(Into::into),
        label: text_sm()
            .text_color(palette.content_secondary)
            .child(cx.t("dataModal.resetAppSettings"))
            .into_any_element(),
        trigger: cx.t("common.reset"),
        confirm: cx.t("common.confirmReset"),
        warning: None,
        extra: None,
        bordered: false,
        confirming: this.page.confirming_all,
        busy: this.moving.is_some() || this.busy(),
        on_trigger: Box::new(DataDialog::click(cx, |this, _, _| this.page.confirming_all = true)),
        on_confirm: Box::new(DataDialog::click(cx, |this, _, cx| {
            this.ask(DataRequest::ResetAppSettings, cx);
        })),
        on_cancel: Box::new(DataDialog::click(cx, |this, _, _| {
            this.page.confirming_all = false;
            this.page.error = None;
        })),
    }
    .render(cx)
}

pub(super) fn view(this: &DataDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let description = with_text(text_sm().id("data-import-export-desc"), cx.t("dataModal.importExportDesc"))
        .test_support()
        .mb(space(3.))
        .text_color(palette.content_secondary);
    let import = transfer("local-data-import", "sync.import", DataRequest::ImportData, this, cx);
    let export = transfer("local-data-export", "sync.export", DataRequest::ExportData, this, cx);
    let error = this.page.error.as_ref().map(|error| {
        let text: SharedString = cx.t(error);
        with_text(text_xs().id("app-settings-reset-error"), text)
            .test_support()
            .mb(space(2.))
            .text_color(palette.danger)
    });
    div()
        .flex()
        .flex_col()
        .child(description)
        .child(
            div().flex().items_center().justify_between().mb(space(3.)).child(outcome(this, cx)).child(
                div().flex().flex_shrink_0().items_center().gap(space(2.)).child(import).child(export),
            ),
        )
        .children(error)
        .child(reset(this, cx))
        .into_any_element()
}
