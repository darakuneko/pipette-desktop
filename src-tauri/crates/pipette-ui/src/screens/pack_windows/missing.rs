// SPDX-License-Identifier: GPL-2.0-or-later
//! The keys a language pack does not translate, grouped by their first part
//! (MissingKeysModal.tsx), over the language packs.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, SharedString, TestSupportExt as _, div};
use pipette_i18n::Args;

use super::window::PackWindow;
use crate::components::{
    Button, ButtonVariant, DisclosureRow, Modal, ModalBody, ModalHeader, ModalHeaderStyle, ModalHeight,
    RemStyled as _,
};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, MODAL_MD, TEXT_SM, TEXT_XS, space};
use crate::theme::ActivePalette as _;

/// The share of the window's height the frame takes (`h-modal-70vh`).
const HEIGHT: f32 = 0.7;

/// The keys under their first parts, in the order the parts first come.
fn grouped(keys: &[String]) -> Vec<(&str, Vec<&str>)> {
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for key in keys {
        let name = key.split('.').next().unwrap_or(key);
        match groups.iter_mut().find(|(group, _)| *group == name) {
            Some((_, keys)) => keys.push(key),
            None => groups.push((name, vec![key])),
        }
    }
    groups
}

impl PackWindow {
    pub(super) fn missing_keys(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let missing = self.missing.clone()?;
        let palette = cx.palette();
        let title = SharedString::from(format!("{}: {}", cx.t("i18n.missingKeys.title"), missing.name));
        let this = cx.entity().downgrade();
        let close = move |_: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
            let _ = this.update(cx, |this, cx| {
                this.missing = None;
                cx.notify();
            });
        };
        let exported = missing.clone();
        let export = Button::new("missing-keys-modal-export", cx.t("keyLabels.actionExport"))
            .variant(ButtonVariant::PackToolbar)
            .disabled(missing.keys.is_empty())
            .on_click(cx.listener(move |this, _, _, cx| {
                let missing = exported.clone();
                this.model.update(cx, |model, cx| model.export_template(missing, cx));
            }));
        let about = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(3.))
            .px(space(4.))
            .py(space(2.))
            .border_bottom_rem(1.)
            .border_color(palette.edge)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(palette.content_muted)
                    .child(cx.t("i18n.missingKeys.description")),
            )
            .child(export);
        let mut list = ModalBody::new("missing-keys-modal-list").px(space(4.)).py(space(2.));
        if missing.keys.is_empty() {
            list = list.child(
                div()
                    .py(space(4.))
                    .text_center()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content_muted)
                    .child(cx.t("i18n.missingKeys.empty")),
            );
        }
        for (name, keys) in grouped(&missing.keys) {
            let open = self.groups.iter().any(|group| group == name);
            let args = Args::new().with("name", name).with("n", keys.len() as f64);
            let group = name.to_owned();
            let toggled = cx.entity().downgrade();
            list = list.child(
                DisclosureRow::new(
                    SharedString::from(format!("missing-keys-group-{name}")),
                    cx.t_args("i18n.missingKeys.group", &args),
                    open,
                )
                .on_toggle(move |_, cx| {
                    let _ = toggled.update(cx, |this, cx| {
                        if this.groups.contains(&group) {
                            this.groups.retain(|open| *open != group);
                        } else {
                            this.groups.push(group.clone());
                        }
                        cx.notify();
                    });
                }),
            );
            if open {
                let keys = keys.iter().map(|key| div().child(SharedString::from((*key).to_owned())));
                list = list.child(
                    div()
                        .id(SharedString::from(format!("missing-keys-of-{name}")))
                        .test_support()
                        .flex()
                        .flex_col()
                        .flex_shrink_0()
                        .gap(space(1.))
                        .pl(space(4.))
                        .pb(space(1.))
                        .text_size(TEXT_XS)
                        .line_height(LINE_XS)
                        .font_family(cx.theme().mono_font_family.clone())
                        .children(keys),
                );
            }
        }
        let header_close = close.clone();
        let header = ModalHeader::new(title.clone(), "missing-keys-modal-close", header_close)
            .style(ModalHeaderStyle::Divided);
        Some(
            Modal::new("missing-keys-modal", title)
                .width(MODAL_MD)
                .height(ModalHeight::Fraction(HEIGHT))
                .bg(palette.surface)
                .font_weight(FontWeight::NORMAL)
                .on_close(close)
                .child(header)
                .child(about)
                .child(list)
                .into_any_element(),
        )
    }
}
