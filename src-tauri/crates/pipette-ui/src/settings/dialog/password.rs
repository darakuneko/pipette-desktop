// SPDX-License-Identifier: GPL-2.0-or-later
//! The sync password of the Data tab (PasswordSection.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, IntoElement, Rgba, SharedString, TestSupportExt as _, Window, div};

use super::super::sync::{PasswordMode, StoredPassword, Strength, SyncRequest};
use super::SettingsDialog;
use super::data::said;
use super::parts::{callout, note, running, text_sm, text_xs, with_text};
use crate::components::{Button, ButtonVariant, TextInput};
use crate::i18n::Translate as _;
use crate::metrics::{RADIUS, space};
use crate::theme::{ActivePalette as _, Palette};

type Cx<'a> = Context<'a, SettingsDialog>;

/// The colour of a strength's bars.
fn score_color(score: u8, palette: &Palette) -> Rgba {
    match score {
        0 | 1 => palette.danger,
        2 | 3 => palette.warning,
        _ => palette.accent,
    }
}

fn strength(strength: &Strength, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let bars = (0..5u8).map(|i| {
        let color =
            if i <= strength.score { score_color(strength.score, &palette) } else { palette.surface_dim };
        div().flex_1().h(space(1.5)).rounded(RADIUS).bg(color)
    });
    let feedback = strength
        .feedback
        .iter()
        .map(|line| text_xs().text_color(palette.content_muted).child(SharedString::from(line.clone())));
    div()
        .id("sync-password-strength")
        .test_support()
        .flex()
        .flex_col()
        .gap(space(1.))
        .child(div().flex().gap(space(1.)).children(bars))
        .children(feedback)
        .into_any_element()
}

/// The stored password, with what can be done about it.
fn stored(this: &SettingsDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let data = &this.props.sync;
    let locked = this.form.busy || !data.authenticated || data.unavailable;
    let change = Button::new("sync-password-change-btn", cx.t("sync.changePassword"))
        .disabled(locked)
        .on_click(SettingsDialog::form_click(cx, |form, _| {
            form.start_change();
            None
        }));
    let mismatch = this.form.password_mismatch(data).then(|| {
        let reenter = Button::new("sync-password-reenter-btn", cx.t("sync.reenterPassword"))
            .disabled(locked)
            .on_click(SettingsDialog::form_click(cx, |form, _| {
                form.start_reenter();
                None
            }));
        div()
            .id("sync-password-mismatch")
            .test_support()
            .flex()
            .flex_col()
            .items_start()
            .gap(space(2.))
            .child(
                with_text(
                    callout("sync-password-mismatch-warning", palette.warning),
                    cx.t("sync.reenterPasswordWarning"),
                )
                .w_full()
                .test_support(),
            )
            .child(reenter)
    });
    div()
        .flex()
        .flex_col()
        .gap(space(2.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(space(2.))
                .child(
                    with_text(text_sm().id("sync-password-set"), cx.t("sync.passwordSet"))
                        .test_support()
                        .text_color(palette.accent),
                )
                .child(change),
        )
        .children(mismatch)
        // A save that failed although a password is stored by now.
        .children(
            this.form
                .password_error
                .as_ref()
                .map(|error| note("sync-password-error", said(error, cx), palette.danger)),
        )
        .into_any_element()
}

pub(super) fn view(this: &mut SettingsDialog, _: &mut Window, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let data = this.props.sync.clone();
    // Nothing can be stored without the OS keychain.
    if data.password == StoredPassword::KeystoreUnavailable {
        let notice = cx.t("sync.keystoreUnavailableNotice");
        return with_text(callout("sync-keystore-unavailable", palette.warning), notice)
            .test_support()
            .into_any_element();
    }
    if data.checking_remote {
        return running("sync-checking-remote", cx.t("sync.checkingRemotePassword"), cx).into_any_element();
    }
    let mode = this.form.mode;
    let busy = this.form.busy;
    if data.password == StoredPassword::Readable && mode == PasswordMode::Idle {
        return stored(this, cx);
    }
    let changing = mode == PasswordMode::Change;
    let reentering = mode == PasswordMode::Reenter;
    let mut part = div().flex().flex_col().gap(space(2.));
    if !busy && data.password == StoredPassword::DecryptFailed {
        let retry = Button::new("sync-password-status-retry-btn", cx.t("sync.retry"))
            .on_click(SettingsDialog::form_click(cx, |_, _| Some(SyncRequest::RefreshPasswordStatus)));
        part = part.child(
            div()
                .id("sync-stored-password-unreadable")
                .test_support()
                .flex()
                .flex_col()
                .items_start()
                .gap(space(2.))
                .child(
                    with_text(
                        callout("sync-stored-password-unreadable-warning", palette.warning),
                        cx.t("sync.storedPasswordUnreadable"),
                    )
                    .w_full()
                    .test_support(),
                )
                .child(retry),
        );
    }
    if busy {
        let key = if changing { "sync.changingPassword" } else { "sync.settingPassword" };
        part = part.child(running("sync-password-busy", cx.t(key), cx));
    } else if changing {
        part = part
            .child(
                with_text(
                    callout("sync-change-password-info", palette.accent),
                    cx.t("sync.changePasswordInfo"),
                )
                .test_support(),
            )
            .child(
                with_text(
                    callout("sync-change-password-close-others", palette.warning),
                    cx.t("sync.passwordChange.closeOtherPcs"),
                )
                .test_support(),
            );
    }
    if !busy && (reentering || (!changing && data.has_remote_password == Some(true))) {
        let hint = callout("sync-existing-password-hint", palette.accent);
        part = part.child(with_text(hint, cx.t("sync.existingPasswordHint")).test_support());
    }
    part = part.child(
        TextInput::new("sync-password-input", &this.password, cx.t("sync.passwordPlaceholder"))
            .tall()
            .placeholder(cx.t("sync.passwordPlaceholder"))
            .disabled(busy || data.unavailable),
    );
    if let Some(rating) = &this.form.strength
        && !busy
        && !reentering
    {
        part = part.child(strength(rating, cx));
    }
    part = part.children(
        this.form
            .password_error
            .as_ref()
            .map(|error| note("sync-password-error", said(error, cx), palette.danger)),
    );
    if !busy {
        let save = Button::new("sync-password-save", cx.t("sync.setPassword"))
            .variant(ButtonVariant::Primary)
            .disabled(!this.form.can_save_password(&data))
            .on_click(SettingsDialog::form_click(cx, |form, _| form.save_password()));
        let cancel = (mode != PasswordMode::Idle).then(|| {
            Button::new("sync-password-reset-cancel", cx.t("common.cancel"))
                .px(space(4.))
                .py(space(2.))
                .on_click(SettingsDialog::form_click(cx, |form, _| {
                    form.clear_password();
                    None
                }))
        });
        part = part.child(div().flex().gap(space(2.)).child(save).children(cancel));
    }
    part.into_any_element()
}
