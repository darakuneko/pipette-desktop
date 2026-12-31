// SPDX-License-Identifier: GPL-2.0-or-later
//! The Data tab (SettingsDataTab.tsx, SyncStatusSection.tsx,
//! DisconnectConfirmButton.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, IntoElement, SharedString, TestSupportExt as _, Window, div,
};

use super::super::sync::{ChangeStatus, Confirming, Message, SyncData, SyncRequest, SyncState};
use super::parts::{callout, heading, label, note, row, rule, text_sm, with_text};
use super::{SettingsDialog, change, password};
use crate::components::{Button, ButtonVariant};
use crate::i18n::Translate as _;
use crate::metrics::space;
use crate::theme::ActivePalette as _;

type Cx<'a> = Context<'a, SettingsDialog>;

/// The text of a message: a key of the catalog, or itself when it is none.
pub(super) fn said(message: &Message, cx: &gpui_kit::App) -> SharedString {
    cx.t(&message.0)
}

/// The connected account with its two-step Disconnect, or the sign-in.
fn account(this: &SettingsDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let data = &this.props.sync;
    let form = &this.form;
    let part = div().flex().flex_col().gap(space(2.));
    if !data.authenticated {
        let text = cx.t(if form.authenticating { "sync.authenticating" } else { "sync.signIn" });
        let sign_in = Button::new("sync-sign-in", text)
            .variant(ButtonVariant::Primary)
            .w_full()
            .disabled(form.authenticating)
            .on_click(SettingsDialog::form_click(cx, |form, _| form.sign_in()));
        return part
            .child(sign_in)
            .children(
                form.auth_error
                    .as_ref()
                    .map(|error| note("sync-auth-error", said(error, cx), palette.danger)),
            )
            .into_any_element();
    }
    let status = with_text(text_sm().id("sync-auth-status"), cx.t("sync.connected"))
        .test_support()
        .text_color(palette.accent);
    let actions: AnyElement = if form.confirming == Some(Confirming::SignOut) {
        let confirm = Button::new("sync-sign-out-confirm", cx.t("sync.confirmDisconnect"))
            .variant(ButtonVariant::DangerOutline)
            .on_click(SettingsDialog::form_click(cx, |form, _| Some(form.sign_out())));
        let cancel = Button::new("sync-sign-out-cancel", cx.t("common.cancel")).on_click(
            SettingsDialog::form_click(cx, |form, _| {
                form.confirming = None;
                None
            }),
        );
        div()
            .flex()
            .flex_col()
            .items_end()
            .child(div().flex().items_center().gap(space(2.)).child(confirm).child(cancel))
            .children(data.hub_enabled.then(|| {
                note("sync-disconnect-hub-warning", cx.t("sync.disconnectHubWarning"), palette.danger)
                    .mt(space(2.))
            }))
            .into_any_element()
    } else {
        Button::new("sync-sign-out", cx.t("sync.signOut"))
            .on_click(SettingsDialog::form_click(cx, |form, _| {
                form.confirming = Some(Confirming::SignOut);
                None
            }))
            .into_any_element()
    };
    part.child(div().flex().items_center().justify_between().gap(space(2.)).child(status).child(actions))
        .children(
            form.sign_out_error
                .as_ref()
                .map(|error| note("sync-sign-out-error", said(error, cx), palette.danger)),
        )
        .into_any_element()
}

fn unavailable(cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let retry = Button::new("sync-retry-btn", cx.t("sync.retry"))
        .on_click(SettingsDialog::form_click(cx, |_, _| Some(SyncRequest::RetryRemoteCheck)));
    callout("sync-unavailable", palette.danger)
        .flex()
        .items_center()
        .justify_between()
        .gap(space(2.))
        .mb(space(4.))
        .p(space(3.))
        .child(text_sm().child(cx.t("sync.unavailable")))
        .child(retry.flex_shrink_0())
        .test_support()
        .into_any_element()
}

fn controls(this: &SettingsDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let data = &this.props.sync;
    let disabled = this.form.sync_disabled(data);
    let auto = data.auto_sync;
    let (id, text, variant) = if auto {
        ("sync-auto-off", "sync.disable", ButtonVariant::Secondary)
    } else {
        ("sync-auto-on", "sync.enable", ButtonVariant::Primary)
    };
    let toggle = Button::new(id, cx.t(text)).variant(variant).disabled(!auto && disabled).on_click(
        cx.listener(|this, _, window, cx| {
            for request in this.form.toggle_auto_sync(&this.props.sync) {
                this.ask(Some(request), cx);
            }
            this.follow_password(window, cx);
        }),
    );
    let now = Button::new("sync-now", cx.t("sync.sync"))
        .variant(ButtonVariant::Primary)
        .disabled(disabled)
        .on_click(SettingsDialog::form_click(cx, |form, _| form.sync_now()));
    div()
        .grid()
        .grid_cols(2)
        .gap(space(3.))
        .mb(space(2.))
        .child(row("sync-auto-row", cx).child(label(cx.t("sync.autoSync"), palette.content)).child(toggle))
        .child(row("sync-manual-row", cx).child(label(cx.t("sync.manualSync"), palette.content)).child(now))
        .into_any_element()
}

/// The state of the sync and how its last run ended.
fn status(data: &SyncData, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    // `mb-6`, of which the rule below gives the first 16 pixels.
    let section = div().flex().flex_col().gap(space(1.)).mb(space(2.));
    let status_label = |text: SharedString, color| {
        with_text(text_sm().id("sync-status-label"), text).test_support().text_color(color)
    };
    if data.state == SyncState::None {
        let key = data
            .readiness
            .map_or_else(|| "sync.noSyncYet".to_owned(), |reason| format!("sync.readiness.{reason}"));
        return section.child(status_label(cx.t(&key), palette.content_muted)).into_any_element();
    }
    let color = match data.state {
        SyncState::Pending => palette.pending,
        SyncState::Syncing | SyncState::Partial => palette.warning,
        SyncState::Error => palette.danger,
        SyncState::Synced | SyncState::None => palette.accent,
    };
    let syncing = data.state == SyncState::Syncing;
    let progress = data.progress.as_ref().filter(|_| syncing);
    let muted = |id: &'static str, text: SharedString| note(id, text, palette.content_muted);
    let count = progress.and_then(|p| Some(format!("{} / {}", p.current?, p.total?)));
    let time = data.last_result.as_ref().and_then(|r| r.time.clone()).filter(|_| !syncing);
    let line = div()
        .flex()
        .items_center()
        .gap(space(2.))
        .child(status_label(cx.t(&format!("statusBar.sync.{}", data.state.id())), color))
        .children(count.map(|count| muted("sync-status-progress", count.into())))
        .children(time.map(|time| muted("sync-status-time", time.into()).ml_auto()));
    let detail = |id: &'static str, color| callout(id, color).px(space(2.)).py(space(1.));
    let mut section = section.child(line).children(
        progress.and_then(|p| p.sync_unit.clone()).map(|unit| muted("sync-status-unit", unit.into())),
    );
    if let Some(result) = &data.last_result {
        let message = result.message.as_deref().unwrap_or("");
        if data.state == SyncState::Error && !message.is_empty() {
            let box_ = detail("sync-status-error-message", palette.danger);
            section = section.child(with_text(box_, cx.t(message)).test_support());
        }
        if data.state == SyncState::Partial && !result.failed_units.is_empty() {
            let units = result
                .failed_units
                .iter()
                .map(|unit| div().pl(space(4.)).child(SharedString::from(format!("• {unit}"))));
            section = section.child(
                detail("sync-status-partial-details", palette.warning)
                    .child(cx.t(message))
                    .child(div().mt(space(1.)).children(units))
                    .test_support(),
            );
        }
    }
    section.into_any_element()
}

/// The Hub part, which this app has no connection for: its switch is shown
/// disabled.
fn hub(data: &SyncData, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let row: Div = if data.hub_enabled {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                with_text(text_sm().id("hub-enabled-status"), cx.t("hub.enabled"))
                    .test_support()
                    .text_color(palette.accent),
            )
            .child(Button::new("hub-enable-toggle", cx.t("hub.disable")).disabled(true))
    } else {
        div().child(
            Button::new("hub-enable-toggle", cx.t("hub.enable"))
                .variant(ButtonVariant::Primary)
                .w_full()
                .disabled(true),
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(space(2.))
        .mb(space(4.))
        .child(row)
        .children(
            (!data.authenticated)
                .then(|| note("hub-requires-auth", cx.t("hub.requiresAuth"), palette.content_muted)),
        )
        .into_any_element()
}

pub(super) fn view(this: &mut SettingsDialog, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let data = this.props.sync.clone();
    let password: AnyElement = if data.change == ChangeStatus::None || this.form.saving_change() {
        div()
            .flex()
            .flex_col()
            .child(password::view(this, window, cx))
            .children(this.form.change_error.as_ref().filter(|_| data.lock.is_none()).map(|error| {
                note("sync-password-change-result-error", said(error, cx), palette.danger).mt(space(2.))
            }))
            .into_any_element()
    } else {
        change::panel(this, cx)
    };
    let lock = (data.change == ChangeStatus::None && !data.format_update_required)
        .then(|| data.lock.as_ref().map(|lock| change::lock_banner(this, lock, cx)))
        .flatten();
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .pt(space(4.))
        // The rules' margins take in those of the parts above them.
        .child(
            div()
                .flex()
                .flex_col()
                .child(heading("sync-account-title", cx.t("sync.googleAccount"), cx))
                .child(account(this, cx)),
        )
        .child(rule(cx))
        .child(heading("data-sync-title", cx.t("settings.dataSync"), cx))
        .children(data.unavailable.then(|| unavailable(cx)))
        .child(
            div()
                .flex()
                .flex_col()
                .mb(space(4.))
                .child(
                    text_sm()
                        .mb(space(2.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.content_secondary)
                        .child(cx.t("sync.encryptionPassword")),
                )
                .child(password),
        )
        .child(controls(this, cx))
        .children(lock)
        .child(status(&data, cx))
        .child(rule(cx))
        .child(heading("pipette-hub-title", cx.t("hub.pipetteHub"), cx))
        .child(hub(&data, cx))
        .into_any_element()
}
