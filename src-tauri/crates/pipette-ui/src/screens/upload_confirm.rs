// SPDX-License-Identifier: GPL-2.0-or-later
//! The question before an upload (UploadConfirmModal.tsx): public or private,
//! and how long a private link lasts.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Entity, FontWeight, IntoElement, SharedString, TestSupportExt as _, div};
use pipette_stats::LocalZone;

use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, IconButton, Modal, RemStyled as _, Select, SelectOption, SelectOptions,
};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_LG, LINE_SM, LINE_XS, MODAL_SM, RADIUS_MD, TEXT_LG, TEXT_SM, TEXT_XS, rem, space};
use crate::state::hub::confirm::{EXPIRY_DAYS, Question, UploadConfirm, Visibility};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The time `days` from now, here, to the minute.
fn expiry(days: u32) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |d| d.as_secs_f64() * 1000.);
    let ms = now + f64::from(days) * 24. * 60. * 60. * 1000.;
    LocalZone::system().parts(ms).map_or_else(String::new, |p| {
        format!("{}-{:02}-{:02} {:02}:{:02}", p.year, p.month, p.day, p.hour, p.minute)
    })
}

/// One of the two choices, with what it means.
fn choice(model: &Entity<UploadConfirm>, question: Question, visibility: Visibility, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let (id, name, about) = match visibility {
        Visibility::Public => (
            "upload-confirm-visibility-public",
            "hub.uploadConfirm.visibilityPublic",
            "hub.uploadConfirm.publicDesc",
        ),
        Visibility::Private => (
            "upload-confirm-visibility-private",
            "hub.uploadConfirm.visibilityPrivate",
            "hub.uploadConfirm.privateDesc",
        ),
    };
    let chosen = question.chosen == visibility;
    let (name, model) = (cx.t(name), model.clone());
    let dot = div()
        .mt(space(0.5))
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(rem(13.))
        .rounded_full()
        .border_rem(1.)
        .border_color(if chosen { palette.accent } else { palette.content_muted })
        .children(chosen.then(|| div().size(rem(7.)).rounded_full().bg(palette.accent)));
    div()
        .id(id)
        .role(gpui_kit::Role::RadioButton)
        .aria_label(name.clone())
        .aria_selected(chosen)
        .test_support()
        .flex()
        .items_start()
        .gap(space(2.))
        .p(space(3.))
        .rounded(RADIUS_MD)
        .border_rem(1.)
        .cursor_pointer()
        .map(|this| {
            if chosen {
                this.border_color(palette.accent).bg(with_alpha(palette.accent, 0.1))
            } else {
                this.border_color(palette.edge)
            }
        })
        .on_click(move |_, _, cx| model.update(cx, |model, cx| model.choose(visibility, cx)))
        .child(dot)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .line_height(LINE_SM)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.content)
                        .child(name),
                )
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .line_height(LINE_XS)
                        .text_color(palette.content_secondary)
                        .child(cx.t(about)),
                ),
        )
        .into_any_element()
}

/// The lifetime of a private link, and the time it ends.
fn lifetime(model: &Entity<UploadConfirm>, days: u32, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let label = cx.t("hub.uploadConfirm.expiryLabel");
    let options = EXPIRY_DAYS.iter().map(|preset| {
        let name = cx.t_args("hub.uploadConfirm.expiryDays", &Args::new().with("count", f64::from(*preset)));
        SelectOption::new(preset.to_string(), name)
    });
    let model = model.clone();
    let select = Select::new(
        "upload-confirm-expiry-select",
        label.clone(),
        SelectOptions::new(options.collect()),
        days.to_string(),
    )
    .on_change(move |value: &SharedString, _, cx| {
        if let Ok(days) = value.parse() {
            model.update(cx, |model, cx| model.choose_days(days, cx));
        }
    });
    let until =
        cx.t_args("hub.uploadConfirm.expiresAtPreview", &Args::new().with("date", expiry(days).as_str()));
    div()
        .mt(space(4.))
        .flex()
        .flex_col()
        .items_start()
        .child(
            div()
                .mb(space(1.))
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.content)
                .child(label),
        )
        .child(select)
        .child(
            div()
                .id("upload-confirm-expiry-preview")
                .role(gpui_kit::Role::Label)
                .aria_label(until.clone())
                .test_support()
                .mt(space(1.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_secondary)
                .child(until),
        )
        .into_any_element()
}

/// The dialog while a question is open.
pub(super) fn upload_confirm(model: &Entity<UploadConfirm>, cx: &App) -> Option<AnyElement> {
    let question = model.read(cx).question()?;
    let palette = cx.palette();
    let title = cx.t(if question.current.is_some() {
        "hub.uploadConfirm.title.update"
    } else {
        "hub.uploadConfirm.title.create"
    });
    let cancel = |model: &Entity<UploadConfirm>| {
        let model = model.clone();
        move |cx: &mut App| model.update(cx, |model, cx| model.cancel(cx))
    };
    let (cross, button, outside) = (cancel(model), cancel(model), cancel(model));
    let header = div()
        .mb(space(4.))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(TEXT_LG)
                .line_height(LINE_LG)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.clone()),
        )
        .child(
            IconButton::new("upload-confirm-close", IconName::X, cx.t("common.close"))
                .on_click(move |_, _, cx| cross(cx)),
        );
    let choices = div()
        .flex()
        .flex_col()
        .gap(space(2.))
        .child(choice(model, question, Visibility::Public, cx))
        .children((!question.public_only).then(|| choice(model, question, Visibility::Private, cx)));
    let warning = question.changes_address().then(|| {
        let text = cx.t("hub.uploadConfirm.warnUrlExpiryChange");
        div()
            .id("upload-confirm-warning")
            .role(gpui_kit::Role::Status)
            .aria_label(text.clone())
            .test_support()
            .mt(space(4.))
            .px(space(3.))
            .py(space(2.))
            .rounded(RADIUS_MD)
            .border_rem(1.)
            .border_color(with_alpha(palette.warning, 0.4))
            .bg(with_alpha(palette.warning, 0.1))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content_secondary)
            .child(text)
    });
    let confirm = model.clone();
    let buttons = div()
        .mt(space(6.))
        .flex()
        .justify_end()
        .gap(space(2.))
        .child(
            Button::new("upload-confirm-cancel", cx.t("hub.uploadConfirm.cancel"))
                .variant(ButtonVariant::Secondary)
                .text_color(palette.content)
                .on_click(move |_, _, cx| button(cx)),
        )
        .child(
            Button::new("upload-confirm-submit", cx.t("hub.uploadConfirm.confirm"))
                .variant(ButtonVariant::Primary)
                .on_click(move |_, _, cx| confirm.update(cx, |model, cx| model.confirm(cx))),
        );
    let modal = Modal::new("upload-confirm", title)
        .width(MODAL_SM)
        .p(space(6.))
        .on_close(move |_, cx| outside(cx))
        .child(header)
        .child(choices)
        .children((question.chosen == Visibility::Private).then(|| lifetime(model, question.days, cx)))
        .children(warning)
        .child(buttons);
    Some(modal.into_any_element())
}
