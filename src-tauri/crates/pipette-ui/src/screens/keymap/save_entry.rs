// SPDX-License-Identifier: GPL-2.0-or-later
//! One saved layout of the Save tab (LayoutStoreEntry.tsx) and the export
//! buttons the tab and its entries share.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, FontWeight, KeyDownEvent, SharedString, TestSupportExt as _, div};

use super::save_tab::{Confirm, SaveTab, date};
use crate::components::{Button, ButtonVariant, NameInput, RemStyled as _};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_SM, LINE_XS, RADIUS_LG, TEXT_SM, TEXT_XS, space};
use crate::state::{ExportAs, SavedEntry, app_state};
use crate::theme::{ActivePalette as _, color::with_alpha};

impl SaveTab {
    pub(super) fn export_buttons(
        prefix: &str,
        export: impl Fn(ExportAs, &mut App) + Clone + 'static,
        disabled: bool,
        cx: &App,
    ) -> Vec<AnyElement> {
        let button = |id: &str, key: &str| {
            Button::new(SharedString::from(format!("{prefix}-{id}")), cx.t(key))
                .variant(ButtonVariant::Format)
                .disabled(disabled)
        };
        let (vil, pdf) = (export.clone(), export.clone());
        vec![
            button("vil", "layoutStore.exportVil")
                .on_click(move |_, _, cx| vil(ExportAs::Vil, cx))
                .into_any_element(),
            button("keymap-c", "layoutStore.exportKeymapC")
                .on_click(move |_, _, cx| export(ExportAs::KeymapC, cx))
                .into_any_element(),
            button("pdf", "layoutStore.exportPdf")
                .on_click(move |_, _, cx| pdf(ExportAs::Pdf, cx))
                .into_any_element(),
        ]
    }

    pub(super) fn entry(&self, entry: &SavedEntry, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let id = entry.id.clone();
        let part = |name: &str| SharedString::from(format!("layout-entry-{name}-{id}"));
        let renaming = self.rename.as_ref().filter(|r| r.id == entry.id);
        let label: SharedString =
            if entry.label.is_empty() { cx.t("common.noLabel") } else { entry.label.clone().into() };
        let title = match renaming {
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
                        this.start_rename(&rename_id, &old, window, cx);
                    }))
                    .test_support()
                    .child(label)
                    .into_any_element()
            }
        };
        let confirming = self.confirm.as_ref().filter(|(of, _)| of == &entry.id).map(|(_, c)| *c);
        let actions: Vec<AnyElement> = match confirming {
            Some(confirm) => {
                let (name, key, variant) = match confirm {
                    Confirm::Delete => ("delete-confirm", "common.confirmDelete", ButtonVariant::RowDanger),
                    Confirm::Load => ("load-confirm", "common.confirmLoad", ButtonVariant::RowAccent),
                };
                let entry_id = entry.id.clone();
                vec![
                    Button::new(part(name), cx.t(key))
                        .variant(variant)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.confirm = None;
                            let layouts = app_state(cx).layouts.clone();
                            layouts.update(cx, |layouts, cx| match confirm {
                                Confirm::Delete => layouts.delete(&entry_id, cx),
                                Confirm::Load => layouts.load(&entry_id, cx),
                            });
                            cx.notify();
                        }))
                        .into_any_element(),
                    Button::new(part("cancel"), cx.t("common.cancel"))
                        .variant(ButtonVariant::RowPlain)
                        .on_click(cx.listener(|this, _, _, cx| this.ask(None, cx)))
                        .into_any_element(),
                ]
            }
            None => {
                let (load, delete) = (entry.id.clone(), entry.id.clone());
                vec![
                    Button::new(part("load"), cx.t("common.load"))
                        .variant(ButtonVariant::RowAccent)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ask(Some((load.clone(), Confirm::Load)), cx);
                        }))
                        .into_any_element(),
                    Button::new(part("delete"), cx.t("layoutStore.delete"))
                        .variant(ButtonVariant::RowDanger)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ask(Some((delete.clone(), Confirm::Delete)), cx);
                        }))
                        .into_any_element(),
                ]
            }
        };
        let version = entry.vil_version.map_or_else(String::new, |version| {
            cx.t_args("layoutStore.versionPrefix", &Args::new().with("version", version)).to_string()
        });
        let export_id = entry.id.clone();
        let exports = Self::export_buttons(
            &part("export"),
            move |export, cx| {
                let layouts = app_state(cx).layouts.clone();
                layouts.update(cx, |layouts, cx| layouts.export_entry(&export_id, export, cx));
            },
            busy,
            cx,
        );
        div()
            .id(part("card"))
            .test_support()
            .relative()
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
                            .child(format!("{version}{}", date(&entry.saved_at))),
                    )
                    .child(div().flex().gap(space(1.)).children(exports)),
            )
            .children(self.hub_row(entry, cx))
            .children(self.renamed.frame(&entry.id, RADIUS_LG, cx))
            .into_any_element()
    }
}
