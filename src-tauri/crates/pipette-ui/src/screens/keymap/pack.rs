// SPDX-License-Identifier: GPL-2.0-or-later
//! What a Key Label that can rewrite the keymap adds to the keymap: the tabs
//! beside the card, the Apply button under its simulation and the dialog that
//! asks before the rewrite (`KeymapPackTabs.tsx`,
//! `KeymapApplyConfirmModal.tsx`).

use gpui_kit::{
    AnyElement, App, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};

use crate::assets::IconName;
use crate::components::{Button, ButtonVariant, IconButton, Modal};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_LG, LINE_SM, MODAL_MD, TEXT_LG, TEXT_SM, space};
use crate::picker::{KeymapPackApplyButton, KeymapPackTabs};
use crate::state::app_state;

/// The index tabs beside the card, while the pack shown can be written.
pub(super) fn pack_tabs(cx: &App) -> Option<AnyElement> {
    let editor = app_state(cx).editor.read(cx);
    let tabs =
        KeymapPackTabs::new(editor.pack_tab()?, editor.pack_name().to_owned()).on_change(|tab, _, cx| {
            let editor = app_state(cx).editor.clone();
            editor.update(cx, |editor, cx| editor.select_pack_tab(tab, cx));
        });
    // A click on a tab is not one on the keymap's background.
    let held = div().id("keymap-pack-tabs-area").on_click(|_, _, cx| cx.stop_propagation()).child(tabs);
    Some(held.into_any_element())
}

/// The Apply button of the simulation, for the card's footer.
pub(super) fn apply_button(cx: &App) -> Option<AnyElement> {
    let editor = app_state(cx).editor.read(cx);
    editor.pack_read_only().then(|| {
        KeymapPackApplyButton::new(|_, cx| {
            let editor = app_state(cx).editor.clone();
            editor.update(cx, |editor, cx| editor.request_apply(cx));
        })
        .busy(editor.applying())
        .failed(editor.apply_failed())
        .into_any_element()
    })
}

fn cancel(cx: &mut App) {
    let editor = app_state(cx).editor.clone();
    editor.update(cx, |editor, cx| editor.cancel_apply(cx));
}

/// The dialog while a rewrite waits to be confirmed or is being written.
pub(super) fn apply_dialog(cx: &App) -> Option<AnyElement> {
    let editor = app_state(cx).editor.read(cx);
    let pending = editor.pending_apply()?;
    let busy = editor.applying();
    let title = cx.t_args("keyLabels.keymapApply.title", &Args::new().with("name", pending.name.as_str()));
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
            IconButton::new("keymap-apply-confirm-close", IconName::X, cx.t("common.close"))
                .on_click(|_, _, cx| cancel(cx)),
        );
    let advice = cx.t("keyLabels.keymapApply.saveRecommendation");
    let body = div()
        .id("keymap-apply-confirm-save-recommendation")
        .test_support()
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .child(advice);
    let buttons = div()
        .mt(space(6.))
        .flex()
        .justify_end()
        .gap(space(2.))
        .child(
            Button::new("keymap-apply-confirm-cancel", cx.t("common.cancel"))
                .variant(ButtonVariant::Secondary)
                .disabled(busy)
                .on_click(|_, _, cx| cancel(cx)),
        )
        .child(
            Button::new("keymap-apply-confirm-apply", cx.t("keyLabels.keymapApply.confirmApply"))
                .variant(ButtonVariant::Primary)
                .disabled(busy)
                .on_click(|_, _, cx| {
                    let editor = app_state(cx).editor.clone();
                    editor.update(cx, |editor, cx| editor.confirm_apply(cx));
                }),
        );
    let modal = Modal::new("keymap-apply-confirm-modal", title)
        .width(MODAL_MD)
        .p(space(6.))
        .on_close(|_, cx| cancel(cx))
        .child(header)
        .child(body)
        .child(buttons);
    Some(modal.into_any_element())
}
