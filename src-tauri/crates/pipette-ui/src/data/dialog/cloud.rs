// SPDX-License-Identifier: GPL-2.0-or-later
//! What is on Drive for no one keyboard, and the files the password does not
//! open (CloudDataContent.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, ElementId, IntoElement, SharedString, TestSupportExt as _, div};

use super::{Confirming, DataDialog, DataRequest};
use crate::data::model::{CloudTarget, cloud_targets};
use crate::i18n::{Args, Translate as _};
use crate::metrics::space;
use crate::rows::{ConfirmRow, row_label, text_sm, text_xs, with_text};
use crate::theme::ActivePalette as _;

type Cx<'a> = Context<'a, DataDialog>;

/// A two-step row that asks for `request` once confirmed.
pub(super) struct Ask {
    pub ids: [ElementId; 4],
    pub label: AnyElement,
    pub trigger: SharedString,
    pub confirm: SharedString,
    pub warning: Option<SharedString>,
    pub extra: Option<AnyElement>,
    pub bordered: bool,
    pub step: Confirming,
    pub request: DataRequest,
}

impl Ask {
    pub fn render(self, this: &DataDialog, cx: &mut Cx) -> AnyElement {
        let step = self.step;
        let request = self.request;
        let confirming = this.page.confirming.as_ref() == Some(&step);
        ConfirmRow {
            ids: self.ids,
            label: self.label,
            trigger: self.trigger,
            confirm: self.confirm,
            warning: self.warning,
            extra: self.extra,
            bordered: self.bordered,
            confirming,
            busy: this.busy(),
            on_trigger: Box::new(DataDialog::click(cx, move |this, _, _| {
                this.page.confirming = Some(step.clone());
            })),
            on_confirm: Box::new(DataDialog::click(cx, move |this, _, cx| this.ask(request.clone(), cx))),
            on_cancel: Box::new(DataDialog::click(cx, |this, _, _| this.page.confirming = None)),
        }
        .render(cx)
    }
}

pub(super) fn ids(row: &str, trigger: &str, confirm: &str, cancel: &str, at: &str) -> [ElementId; 4] {
    [row, trigger, confirm, cancel].map(|prefix| ElementId::from(SharedString::from(format!("{prefix}{at}"))))
}

fn target(this: &DataDialog, target: CloudTarget, cx: &mut Cx) -> AnyElement {
    let key = format!("sync.resetTarget.{}", target.id());
    Ask {
        ids: ids(
            "cloud-data-row-",
            "cloud-data-reset-",
            "cloud-data-confirm-",
            "cloud-data-cancel-",
            target.id(),
        ),
        label: row_label(cx.t(&key), false, cx),
        trigger: cx.t("common.reset"),
        confirm: cx.t("common.confirmDelete"),
        warning: Some(cx.t("sync.resetTargetsConfirm")),
        extra: None,
        bordered: true,
        step: Confirming::Target(target),
        request: DataRequest::ResetCloud(target),
    }
    .render(this, cx)
}

pub(super) fn view(this: &DataDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let muted = |id: &'static str, text: SharedString| {
        with_text(text_sm().id(id), text).test_support().text_color(palette.content_muted)
    };
    let scan = this.props.scan.as_ref();
    if this.props.scanning && scan.is_none() {
        return muted("cloud-data-scanning", cx.t("sync.scanning"))
            .text_center()
            .py(space(4.))
            .into_any_element();
    }
    let error = this.page.error.as_ref().map(|error| {
        with_text(text_xs().id("cloud-data-error"), cx.t(error)).test_support().text_color(palette.danger)
    });
    let targets = scan.map(cloud_targets).unwrap_or_default();
    let files = scan.map(|scan| scan.undecryptable.as_slice()).unwrap_or_default();
    let mut content = div().flex().flex_col().gap(space(4.)).children(error);
    if targets.is_empty() && files.is_empty() {
        content = content.child(muted("cloud-data-empty", cx.t("sync.noRemoteData")));
    }
    if !targets.is_empty() {
        let rows = targets.into_iter().map(|one| target(this, one, cx)).collect::<Vec<_>>();
        content = content.child(div().flex().flex_col().gap(space(2.)).children(rows));
    }
    if !files.is_empty() {
        let count = cx.t_args("sync.undecryptableCount", &Args::new().with("count", files.len() as f64));
        let rows = files
            .iter()
            .map(|(id, label)| {
                Ask {
                    ids: ids(
                        "undecryptable-file-",
                        "undecryptable-delete-",
                        "undecryptable-delete-confirm-",
                        "undecryptable-delete-cancel-",
                        id,
                    ),
                    label: row_label(label.clone().into(), true, cx),
                    trigger: cx.t("common.delete"),
                    confirm: cx.t("common.confirmDelete"),
                    warning: None,
                    extra: None,
                    bordered: true,
                    step: Confirming::File(id.clone()),
                    request: DataRequest::DeleteCloudFile(id.clone()),
                }
                .render(this, cx)
            })
            .collect::<Vec<_>>();
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(space(2.))
                .child(muted("cloud-data-undecryptable-count", count))
                .child(div().flex().flex_col().gap(space(1.)).children(rows)),
        );
    }
    content.into_any_element()
}
