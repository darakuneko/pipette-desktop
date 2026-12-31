// SPDX-License-Identifier: GPL-2.0-or-later
//! One saved favorite in the favorites column.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, KeyDownEvent, SharedString, TestSupportExt as _, div};

use super::favorites::FavoritesPanel;
use super::save_tab::date;
use crate::components::{Button, ButtonVariant, NameInput, RemStyled as _};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS_LG, TEXT_SM, TEXT_XS, space};
use crate::state::favorites::Favorite;
use crate::theme::{ActivePalette as _, color::with_alpha};

impl FavoritesPanel {
    pub(super) fn entry(&self, entry: &Favorite, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let part = |name: &str| SharedString::from(format!("favorite-{name}-{}", entry.id));
        let title = match self.rename.as_ref().filter(|r| r.id == entry.id) {
            Some(rename) => div()
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        window.prevent_default();
                        this.rename = None;
                        cx.notify();
                    }
                }))
                .child(
                    NameInput::new(part("rename-input"), &rename.input, cx.t("common.labelPlaceholder"))
                        .bold(),
                )
                .into_any_element(),
            None => {
                let label: SharedString =
                    if entry.label.is_empty() { cx.t("common.noLabel") } else { entry.label.clone().into() };
                let renamed = entry.clone();
                div()
                    .id(part("label"))
                    .role(gpui_kit::Role::Button)
                    .aria_label(label.clone())
                    .cursor_pointer()
                    .truncate()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .font_weight(FontWeight::SEMIBOLD)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_rename(&renamed, window, cx);
                    }))
                    .test_support()
                    .child(label)
                    .into_any_element()
            }
        };
        let id = entry.id.clone();
        let actions: Vec<AnyElement> = if self.confirm.as_deref() == Some(entry.id.as_str()) {
            vec![
                Button::new(part("delete-confirm"), cx.t("common.confirmDelete"))
                    .variant(ButtonVariant::RowDanger)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.confirm = None;
                        this.model.update(cx, |model, cx| model.delete(&id, cx));
                        cx.notify();
                    }))
                    .into_any_element(),
                Button::new(part("delete-cancel"), cx.t("common.cancel"))
                    .variant(ButtonVariant::RowPlain)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm = None;
                        cx.notify();
                    }))
                    .into_any_element(),
            ]
        } else {
            let asked = id.clone();
            vec![
                Button::new(part("load"), cx.t("common.load"))
                    .variant(ButtonVariant::RowPlain)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.update(cx, |model, cx| model.load(&id, cx));
                    }))
                    .into_any_element(),
                Button::new(part("delete"), cx.t("favoriteStore.delete"))
                    .variant(ButtonVariant::RowDanger)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.confirm = Some(asked.clone());
                        cx.notify();
                    }))
                    .into_any_element(),
            ]
        };
        let exported = entry.id.clone();
        let export = Button::new(part("export"), cx.t("favoriteStore.export"))
            .variant(ButtonVariant::RowPlain)
            .disabled(busy)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.model.update(cx, |model, cx| model.export_saved(Some(exported.clone()), cx));
            }));
        div()
            .id(part("card"))
            .test_support()
            .flex_shrink_0()
            .rounded(RADIUS_LG)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(with_alpha(palette.surface, 0.2))
            .p(space(3.))
            .hover(move |style| style.border_color(with_alpha(palette.content_muted, 0.3)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb(space(1.))
                    .child(div().flex_1().min_w_0().child(title))
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(space(0.5))
                            .ml(space(2.))
                            .children(actions),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .line_height(LINE_XS)
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(palette.content_muted)
                            .child(date(&entry.saved_at)),
                    )
                    .child(export),
            )
            .children(self.hub_row(entry, cx))
            .into_any_element()
    }
}
