// SPDX-License-Identifier: GPL-2.0-or-later
//! The confirmation of a lock while recording is on
//! (LockRecOffConfirmModal.tsx): locking stops the recording first, as the
//! gate would ask for the unlock again at once.

use gpui_kit::{AnyElement, App, FontWeight, IntoElement, ParentElement as _, Styled as _, Window, div};

use crate::assets::IconName;
use crate::components::{Button, ButtonVariant, IconButton, Modal};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_LG, LINE_SM, MODAL_MD, TEXT_LG, TEXT_SM, space};
use crate::state::app_state;
use crate::theme::ActivePalette as _;

fn cancel(cx: &mut App) {
    let editor = app_state(cx).editor.clone();
    editor.update(cx, |editor, cx| editor.cancel_lock(cx));
}

/// The dialog while a lock waits to be confirmed.
pub(super) fn lock_confirm(cx: &App) -> Option<AnyElement> {
    if !app_state(cx).editor.read(cx).lock_confirm() {
        return None;
    }
    let title = cx.t("security.lockRecConfirmTitle");
    let palette = cx.palette();
    let close = IconButton::new("lock-rec-confirm-close", IconName::X, cx.t("common.close"))
        .on_click(|_, _, cx| cancel(cx));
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
        .child(close);
    let body = div()
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .text_color(palette.content)
        .child(cx.t("security.lockRecConfirmBody"));
    let buttons = div()
        .mt(space(6.))
        .flex()
        .justify_end()
        .gap(space(2.))
        .child(
            Button::new("lock-rec-confirm-cancel", cx.t("common.cancel"))
                .variant(ButtonVariant::Secondary)
                .on_click(|_, _, cx| cancel(cx)),
        )
        .child(
            Button::new("lock-rec-confirm-confirm", cx.t("security.lock"))
                .variant(ButtonVariant::Primary)
                .on_click(|_, _: &mut Window, cx| {
                    let editor = app_state(cx).editor.clone();
                    editor.update(cx, |editor, cx| editor.confirm_lock(cx));
                }),
        );
    let modal = Modal::new("lock-rec-confirm", title)
        .width(MODAL_MD)
        .p(space(6.))
        .on_close(|_, cx| cancel(cx))
        .child(header)
        .child(body)
        .child(buttons);
    Some(modal.into_any_element())
}
