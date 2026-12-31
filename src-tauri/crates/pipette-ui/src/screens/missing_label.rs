// SPDX-License-Identifier: GPL-2.0-or-later
//! The notice that the connected keyboard's Key Label is not installed
//! (MissingKeyLabelDialog.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Entity, FontWeight, IntoElement, div};

use crate::assets::IconName;
use crate::components::{Button, ButtonVariant, IconButton, Modal};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_BASE, LINE_SM, MODAL_MD, TEXT_BASE, TEXT_SM, space};
use crate::state::missing_label::MissingLabelModel;
use crate::theme::ActivePalette as _;

/// The dialog while the keyboard's label is missing.
pub(super) fn missing_label_dialog(model: &Entity<MissingLabelModel>, cx: &App) -> Option<AnyElement> {
    let name = model.read(cx).missing()?.name.clone();
    let palette = cx.palette();
    let title = cx.t("keyLabels.missingTitle");
    let close = |model: &Entity<MissingLabelModel>| {
        let model = model.clone();
        move |cx: &mut App| model.update(cx, |model, cx| model.dismiss(cx))
    };
    let (cross, button, outside) = (close(model), close(model), close(model));
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .mb(space(3.))
        .child(
            div()
                .text_size(TEXT_BASE)
                .line_height(LINE_BASE)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.clone()),
        )
        .child(
            IconButton::new("missing-key-label-close", IconName::X, cx.t("common.close"))
                .on_click(move |_, _, cx| cross(cx)),
        );
    let message = cx.t_args("keyLabels.missingMessage", &Args::new().with("name", name.as_str()));
    let hint = Args::new()
        .with("name", name.as_str())
        .with("settings", cx.t("settings.title").to_string())
        .with("tools", cx.t("settings.tabTools").to_string())
        .with("keyLabels", cx.t("keyLabels.manageRow").to_string());
    let text = |text| div().text_size(TEXT_SM).line_height(LINE_SM).child(text);
    let modal = Modal::new("missing-key-label-dialog", title)
        .width(MODAL_MD)
        .p(space(5.))
        .bg(palette.surface)
        .on_close(move |_, cx| outside(cx))
        .child(header)
        .child(text(message).mb(space(2.)))
        .child(
            text(cx.t_args("keyLabels.missingHint", &hint))
                .mb(space(4.))
                .text_color(palette.content_secondary),
        )
        .child(
            div().flex().justify_end().child(
                Button::new("missing-key-label-close-button", cx.t("keyLabels.missingClose"))
                    .variant(ButtonVariant::PackToolbar)
                    .on_click(move |_, _, cx| button(cx)),
            ),
        );
    Some(modal.into_any_element())
}
