// SPDX-License-Identifier: GPL-2.0-or-later
//! An unfinished password change of this machine
//! (PasswordChangeStatusPanel.tsx) and a change lock on Google Drive
//! (PasswordChangeLockBanner.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, ElementId, IntoElement, SharedString, TestSupportExt as _, div};

use super::super::sync::{ChangeStatus, ChangeStep, Confirming, DriveLock, SyncForm, SyncRequest};
use super::SettingsDialog;
use super::data::said;
use super::parts::{Click, ConfirmRow, callout, note, row_label, running, text_sm, with_text};
use crate::components::{Button, ButtonVariant};
use crate::i18n::{Args, Translate as _};
use crate::metrics::space;
use crate::theme::ActivePalette as _;

type Cx<'a> = Context<'a, SettingsDialog>;

fn action(request: SyncRequest) -> impl Fn(&mut SyncForm) -> Option<SyncRequest> {
    move |form| form.change_action(request.clone())
}

fn click(cx: &mut Cx, run: impl Fn(&mut SyncForm) -> Option<SyncRequest> + 'static) -> Click {
    Box::new(SettingsDialog::form_click(cx, move |form, _| run(form)))
}

fn confirm(cx: &mut Cx, step: Confirming) -> Click {
    click(cx, move |form| {
        form.confirming = Some(step.clone());
        None
    })
}

fn cancel(cx: &mut Cx) -> Click {
    click(cx, |form| {
        form.confirming = None;
        None
    })
}

/// The direction and step of a change, as lines.
fn state_lines(status: &ChangeStatus, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let box_ = callout("sync-password-change-state", palette.warning)
        .px(space(2.))
        .py(space(1.))
        .flex()
        .flex_col()
        .gap(space(1.));
    let line = |id: &'static str, text: SharedString| with_text(div().id(id), text).test_support();
    let steps = |to_new: bool, step: ChangeStep, cx: &mut Cx| {
        let direction = cx.t(if to_new { "sync.passwordChange.toNew" } else { "sync.passwordChange.toOld" });
        let step = cx.t(&format!("sync.passwordChange.step.{}", step.id()));
        let step = cx.t_args("sync.passwordChange.stepLabel", &Args::new().with("step", step.to_string()));
        [line("sync-password-change-direction", direction), line("sync-password-change-step", step)]
    };
    match status {
        ChangeStatus::InProgress { to_new, step, lock_lost, .. } => {
            box_.children(steps(*to_new, *step, cx)).children(
                lock_lost
                    .then(|| line("sync-password-change-lock-lost", cx.t("sync.passwordChange.lockLost"))),
            )
        }
        ChangeStatus::KeysUnavailable { to_new, step } => box_
            .children(steps(*to_new, *step, cx))
            .child(line("sync-password-change-keys", cx.t("sync.passwordChange.keysUnavailable"))),
        ChangeStatus::Invalid | ChangeStatus::None => box_.child(cx.t("sync.passwordChange.invalidState")),
    }
    .test_support()
    .into_any_element()
}

pub(super) fn panel(this: &SettingsDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let status = this.props.sync.change.clone();
    let busy = this.form.change_running;
    let mut part = div().id("sync-password-change-panel").test_support().flex().flex_col().gap(space(2.));
    if busy {
        part = part.child(running("sync-password-change-running", cx.t("sync.passwordChange.working"), cx));
    }
    part = part.child(state_lines(&status, cx)).children(
        this.form
            .change_error
            .as_ref()
            .map(|error| note("sync-password-change-error", said(error, cx), palette.danger)),
    );
    if status != ChangeStatus::Invalid {
        let resume = Button::new("sync-password-change-resume", cx.t("sync.passwordChange.resume"))
            .variant(ButtonVariant::Primary)
            .disabled(busy)
            .on_click(SettingsDialog::form_click(cx, |form, _| form.change_action(SyncRequest::Resume)));
        let revert = match &status {
            ChangeStatus::InProgress { to_new, step: ChangeStep::Reencrypting, .. } => {
                let key = if *to_new {
                    "sync.passwordChange.revertToOld"
                } else {
                    "sync.passwordChange.revertToNew"
                };
                Some(Button::new("sync-password-change-revert", cx.t(key)).disabled(busy).on_click(
                    SettingsDialog::form_click(cx, |form, _| form.change_action(SyncRequest::Revert)),
                ))
            }
            _ => None,
        };
        part = part.child(div().flex().gap(space(2.)).child(resume).children(revert));
    }
    if let ChangeStatus::InProgress { undecryptable, .. } = &status
        && !undecryptable.is_empty()
    {
        let mut files = div()
            .id("sync-password-change-undecryptable")
            .test_support()
            .flex()
            .flex_col()
            .gap(space(1.))
            .child(
                text_sm().text_color(palette.content_muted).child(cx.t("sync.passwordChange.undecryptable")),
            );
        for (id, name) in undecryptable {
            let element = |part: &str| {
                ElementId::from(SharedString::from(format!("sync-password-change-file-{part}{id}")))
            };
            let delete = SyncRequest::DeleteUndecryptable(id.clone());
            let row = ConfirmRow {
                ids: [element(""), element("delete-"), element("confirm-"), element("cancel-")],
                label: row_label(name.clone().into(), true, cx),
                extra: None,
                bordered: true,
                trigger: cx.t("common.delete"),
                confirm: cx.t("common.confirmDelete"),
                warning: None,
                confirming: this.form.confirming == Some(Confirming::File(id.clone())),
                busy,
                on_trigger: confirm(cx, Confirming::File(id.clone())),
                on_confirm: click(cx, action(delete)),
                on_cancel: cancel(cx),
            };
            files = files.child(row.render(cx));
        }
        part = part.child(files);
    }
    let abandon = ConfirmRow {
        ids: [
            "sync-password-change-abandon-row".into(),
            "sync-password-change-abandon".into(),
            "sync-password-change-abandon-confirm".into(),
            "sync-password-change-abandon-cancel".into(),
        ],
        label: row_label(cx.t("sync.passwordChange.abandonLabel"), false, cx),
        extra: None,
        bordered: true,
        trigger: cx.t("sync.passwordChange.abandon"),
        confirm: cx.t("sync.passwordChange.confirmAbandon"),
        warning: Some(cx.t("sync.passwordChange.abandonWarning")),
        confirming: this.form.confirming == Some(Confirming::Abandon),
        busy,
        on_trigger: confirm(cx, Confirming::Abandon),
        on_confirm: click(cx, action(SyncRequest::Abandon)),
        on_cancel: cancel(cx),
    };
    part.child(abandon.render(cx)).into_any_element()
}

pub(super) fn lock_banner(this: &SettingsDialog, lock: &DriveLock, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let message = cx.t(if lock.own_machine {
        "sync.passwordChange.ownLockLeft"
    } else {
        "sync.passwordChange.blockedByOtherDevice"
    });
    let started = lock
        .started_at
        .as_ref()
        .map(|time| cx.t_args("sync.passwordChange.lockStartedAt", &Args::new().with("time", time.as_str())));
    let release = ConfirmRow {
        ids: [
            "sync-password-change-release-row".into(),
            "sync-password-change-release".into(),
            "sync-password-change-release-confirm".into(),
            "sync-password-change-release-cancel".into(),
        ],
        label: row_label(cx.t("sync.passwordChange.releaseLockLabel"), false, cx),
        extra: None,
        bordered: true,
        trigger: cx.t("sync.passwordChange.releaseLock"),
        confirm: cx.t("sync.passwordChange.confirmRelease"),
        warning: Some(cx.t("sync.passwordChange.releaseWarning")),
        confirming: this.form.confirming == Some(Confirming::Release),
        busy: this.form.change_running,
        on_trigger: confirm(cx, Confirming::Release),
        on_confirm: click(cx, action(SyncRequest::ReleaseLocks)),
        on_cancel: cancel(cx),
    };
    div()
        .id("sync-password-change-lock")
        .test_support()
        .flex()
        .flex_col()
        .gap(space(2.))
        .mb(space(4.))
        .child(
            callout("sync-password-change-lock-box", palette.warning)
                .px(space(2.))
                .py(space(1.))
                .flex()
                .flex_col()
                .gap(space(1.))
                .child(with_text(div().id("sync-password-change-lock-message"), message).test_support())
                .children(started.map(|text| {
                    with_text(div().id("sync-password-change-lock-started"), text).test_support()
                }))
                .test_support(),
        )
        .child(release.render(cx))
        .children(
            this.form
                .change_error
                .as_ref()
                .map(|error| note("sync-password-change-lock-error", said(error, cx), palette.danger)),
        )
        .into_any_element()
}
