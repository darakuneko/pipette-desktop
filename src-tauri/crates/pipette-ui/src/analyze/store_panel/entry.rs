// SPDX-License-Identifier: GPL-2.0-or-later
//! What the panel draws: the box a condition is saved from, and the saved
//! conditions with their actions.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};
use pipette_stats::format::format_date;

use super::{StoreEvent, StorePanel};
use crate::analyze::ports::{ConditionChange, ConditionError, SavedCondition};
use crate::components::{Button, ButtonVariant, NameInput, RemStyled as _, TextInput, Tooltip};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS_LG, TEXT_2XS, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

impl StorePanel {
    /// The label box with Save, and the export of the shown conditions.
    pub(super) fn current(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let submit = cx.listener(|this, _, _, cx| this.submit(cx));
        let input =
            TextInput::new("analyze-filter-store-save-input", &self.label, cx.t("common.labelPlaceholder"))
                .compact();
        let buttons = if self.overwrite.is_some() {
            vec![
                Button::new(
                    "analyze-filter-store-overwrite-confirm",
                    cx.t("analyzeFilterStore.confirmOverwrite"),
                )
                .variant(ButtonVariant::DangerXs)
                .disabled(self.saving || !self.ready)
                .on_click(submit)
                .into_any_element(),
                Button::new("analyze-filter-store-overwrite-cancel", cx.t("common.cancel"))
                    .variant(ButtonVariant::OutlineXs)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.overwrite = None;
                        cx.notify();
                    }))
                    .into_any_element(),
            ]
        } else {
            vec![
                Button::new("analyze-filter-store-save-submit", cx.t("common.save"))
                    .variant(ButtonVariant::PrimaryXs)
                    .disabled(self.saving || !self.ready || self.typed(cx).is_empty())
                    .on_click(submit)
                    .into_any_element(),
            ]
        };
        let form = div()
            .flex()
            .gap(space(2.))
            .child(div().flex_1().min_w_0().child(input))
            .children(buttons.into_iter().map(|b| div().flex_shrink_0().child(b)));
        let flash = self.saved_flash.as_ref().map(|_| {
            let text = cx.t("common.saved");
            div()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.success)
                .child(text.clone())
                .id("analyze-filter-store-saved-flash")
                .role(Role::Status)
                .aria_label(text)
                .test_support()
        });
        let export = self.ready.then(|| {
            Button::new("analyze-filter-store-export-current-csv", cx.t("analyzeFilterStore.csv"))
                .variant(ButtonVariant::Format)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(StoreEvent::ExportShown)))
        });
        let row = div()
            .flex()
            .items_center()
            .gap(space(1.))
            .mt(space(2.))
            .children(flash)
            .child(div().ml_auto().children(export));
        div()
            .flex_shrink_0()
            .rounded(RADIUS_LG)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(with_alpha(palette.surface, 0.2))
            .p(space(3.))
            .child(form)
            .child(row)
    }

    fn entry(&self, entry: &SavedCondition, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let id = entry.id.clone();
        let part = |name: &str| SharedString::from(format!("analyze-filter-store-{name}-{id}"));
        let label: SharedString =
            if entry.label.is_empty() { cx.t("common.noLabel") } else { entry.label.clone().into() };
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
                let (rename_id, old) = (entry.id.clone(), entry.label.clone());
                let title = div()
                    .id(part("entry-label"))
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .cursor_pointer()
                    .truncate()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .font_weight(FontWeight::SEMIBOLD)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_rename(&rename_id, &old, window, cx);
                    }))
                    .test_support()
                    .child(label.clone())
                    .into_any_element();
                if entry.label.is_empty() {
                    title
                } else {
                    Tooltip::new(part("label-tooltip"), label, title).into_any_element()
                }
            }
        };
        let actions: Vec<AnyElement> = if self.deleting.as_ref() == Some(&entry.id) {
            let delete = entry.id.clone();
            vec![
                Button::new(part("delete-confirm"), cx.t("common.confirmDelete"))
                    .variant(ButtonVariant::RowDanger)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.deleting = None;
                        let entry = this.entries.iter().find(|e| e.id == delete);
                        // Its post goes after it.
                        let linked = entry.and_then(|e| e.link.clone()).zip(this.uid.clone());
                        let change = ConditionChange::Delete { id: delete.clone() };
                        let done = move |_: &mut Self,
                                         result: Result<(), ConditionError>,
                                         cx: &mut Context<Self>| {
                            if let Some((link, uid)) = linked.filter(|_| result.is_ok()) {
                                cx.emit(StoreEvent::Deleted { uid, link });
                            }
                        };
                        this.change(change, done, cx);
                        cx.notify();
                    }))
                    .into_any_element(),
                Button::new(part("delete-cancel"), cx.t("common.cancel"))
                    .variant(ButtonVariant::RowPlain)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.deleting = None;
                        cx.notify();
                    }))
                    .into_any_element(),
            ]
        } else {
            let (load, delete) = (entry.id.clone(), entry.id.clone());
            vec![
                Button::new(part("load"), cx.t("common.load"))
                    .variant(ButtonVariant::RowPlain)
                    .disabled(self.loading || !self.ready)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(StoreEvent::Load(load.clone()))))
                    .into_any_element(),
                Button::new(part("delete"), cx.t("common.delete"))
                    .variant(ButtonVariant::RowDanger)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.deleting = Some(delete.clone());
                        cx.notify();
                    }))
                    .into_any_element(),
            ]
        };
        let summary = (!entry.summary.is_empty()).then(|| {
            let text: SharedString = entry.summary.clone().into();
            let line = div()
                .truncate()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_muted)
                .child(text.clone())
                .id(part("entry-summary"))
                .role(Role::Status)
                .aria_label(text.clone())
                .test_support()
                .into_any_element();
            div().mb(space(1.)).child(Tooltip::new(part("summary-tooltip"), text, line))
        });
        let export = self.ready.then(|| {
            let export = entry.id.clone();
            Button::new(part("csv"), cx.t("analyzeFilterStore.csv"))
                .variant(ButtonVariant::Format)
                .disabled(self.loading)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(StoreEvent::Export(export.clone()))))
        });
        div()
            .id(part("entry"))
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
            .children(summary)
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
                            .child(format_date(&self.zone, &entry.saved_at)),
                    )
                    .children(export),
            )
            .children(self.post_row(entry, cx).map(|row| {
                // Its lines wrap in the panel rather than widen it.
                div().w_0().min_w_full().child(row)
            }))
            .into_any_element()
    }

    /// The saved conditions under their heading.
    pub(super) fn list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let heading = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(space(2.))
            .child(
                div()
                    .child(SharedString::from(cx.t("common.synced").to_uppercase()))
                    .text_size(TEXT_2XS)
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.content_muted),
            )
            .child(
                div()
                    .rounded_full()
                    .px(space(1.5))
                    .py(rem(1.))
                    .bg(palette.surface_dim)
                    .text_size(TEXT_2XS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.content_muted)
                    .child(self.entries.len().to_string()),
            )
            .child(div().flex_1().h(rem(1.)).bg(palette.edge));
        let body = if self.entries.is_empty() {
            let text = cx.t("analyzeFilterStore.empty");
            div()
                .py(space(6.))
                .text_center()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_muted)
                .child(text.clone())
                .id("analyze-filter-store-empty")
                .role(Role::Status)
                .aria_label(text)
                .test_support()
                .into_any_element()
        } else {
            let cards: Vec<_> = self.entries.iter().map(|entry| self.entry(entry, cx)).collect();
            div()
                .id("analyze-filter-store-list")
                .test_support()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap(space(2.))
                .overflow_y_scroll()
                .children(cards)
                .into_any_element()
        };
        div().flex().flex_col().flex_1().min_h_0().gap(space(3.)).child(heading).child(body)
    }
}
