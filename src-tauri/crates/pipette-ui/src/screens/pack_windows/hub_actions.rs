// SPDX-License-Identifier: GPL-2.0-or-later
//! The Hub actions on an installed pack's second line (PackHubActions.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, ElementId, Role, SharedString, TestSupportExt as _, div};

use super::hub_tab::open_post;
use super::window::PackWindow;
use crate::components::{Button, ButtonVariant};
use crate::i18n::Translate as _;
use crate::metrics::space;
use crate::state::packs::{PackKind, PackRow};
use crate::theme::ActivePalette as _;

/// What a row's post can be done with.
struct Shown {
    open: bool,
    upload: bool,
    sync: bool,
    update_remove: bool,
    /// Upload, Update and Remove can be pressed.
    write: bool,
}

/// Which actions `row` offers. Language and theme packs hide what the account
/// cannot write; key labels show it off.
fn shown(kind: PackKind, row: &PackRow, own: bool, can_write: bool) -> Shown {
    let posted = row.post.is_some();
    if kind == PackKind::KeyLabels {
        let line = !row.builtin && (posted || own);
        return Shown {
            open: line && posted,
            upload: line && !posted && own,
            sync: line && posted && !own,
            update_remove: line && posted && own,
            write: can_write,
        };
    }
    let update_remove = posted && own && can_write;
    Shown {
        open: posted,
        upload: !row.builtin && !posted && can_write,
        sync: !row.builtin && posted && !update_remove,
        update_remove: !row.builtin && update_remove,
        write: true,
    }
}

impl PackWindow {
    pub(super) fn hub_actions(&self, row: &PackRow, busy: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let palette = cx.palette();
        let model = self.model.read(cx);
        let kind = model.kind();
        let shown = shown(kind, row, model.is_own(row, cx), model.can_write(cx));
        let origin = model.origin(cx);
        let update = model
            .hub_time(row, cx)
            .flatten()
            .is_some_and(|server| row.hub_updated_at.as_deref().is_none_or(|local| server > local));
        let prefix = Self::prefix(kind);
        let key = row.id.clone();
        let part = |name: &str| SharedString::from(format!("{prefix}-{name}-{key}"));
        let confirming = self.confirm_remove.as_deref() == Some(row.id.as_str());
        // The question of the key labels takes the whole line.
        let replaced = kind == PackKind::KeyLabels && shown.update_remove && confirming;
        let link = |id: SharedString, key: &str, variant: ButtonVariant, cx: &mut Context<Self>| {
            Button::new(id, cx.t(key)).variant(variant)
        };
        let mut actions: Vec<AnyElement> = Vec::new();
        let (id, post) = (row.id.clone(), row.post.clone().unwrap_or_default());
        if shown.open && !replaced {
            let open = open_post(&origin, kind, &post);
            let button = link(part("open"), "hub.openInBrowser", ButtonVariant::LinkAccent, cx)
                .disabled(busy)
                .on_click(move |_, _, cx| open(cx));
            actions.push(button.into_any_element());
        }
        if shown.upload && !replaced {
            let id = id.clone();
            let button = link(part("upload"), "keyLabels.actionUpload", ButtonVariant::LinkAccent, cx)
                .disabled(busy || !shown.write)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |model, cx| model.upload(&id, cx));
                }));
            actions.push(button.into_any_element());
        }
        if shown.sync && !replaced {
            let (id, post) = (id.clone(), post.clone());
            let button = link(part("sync"), "keyLabels.actionSync", ButtonVariant::LinkAccent, cx)
                .disabled(busy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |model, cx| model.sync_post(&id, &post, cx));
                }));
            let dot = update.then(|| {
                let text = cx.t("keyLabels.actionSync");
                div()
                    .id(ElementId::Name(part("update-available")))
                    .role(Role::Status)
                    .aria_label(text)
                    .test_support()
                    .flex_shrink_0()
                    .size(space(1.5))
                    .rounded_full()
                    .bg(palette.success)
            });
            actions.push(
                div().flex().items_center().gap(space(1.)).children(dot).child(button).into_any_element(),
            );
        }
        if !shown.update_remove {
            return actions;
        }
        if confirming {
            let (id, post) = (id.clone(), post.clone());
            let confirm = link(part("confirm-remove"), "hub.confirmRemove", ButtonVariant::LinkDanger, cx)
                .disabled(busy || !shown.write)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.confirm_remove = None;
                    this.model.update(cx, |model, cx| model.remove_post(&id, &post, cx));
                    cx.notify();
                }));
            let cancel = link(part("cancel-remove"), "common.cancel", ButtonVariant::LinkMuted, cx).on_click(
                cx.listener(|this, _, _, cx| {
                    this.confirm_remove = None;
                    cx.notify();
                }),
            );
            actions.push(confirm.into_any_element());
            actions.push(cancel.into_any_element());
        } else {
            let (updated, post) = (id.clone(), post.clone());
            let update = link(part("update"), "keyLabels.actionUpdate", ButtonVariant::LinkAccent, cx)
                .disabled(busy || !shown.write)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |model, cx| model.update_post(&updated, &post, cx));
                }));
            let remove = link(part("remove"), "keyLabels.actionRemove", ButtonVariant::LinkDanger, cx)
                .disabled(busy || !shown.write)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.confirm_remove = Some(id.clone());
                    cx.notify();
                }));
            actions.push(update.into_any_element());
            actions.push(remove.into_any_element());
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(post: Option<&str>) -> PackRow {
        PackRow { id: "a".to_owned(), post: post.map(str::to_owned), ..PackRow::default() }
    }

    fn of(shown: &Shown) -> [bool; 4] {
        [shown.open, shown.upload, shown.sync, shown.update_remove]
    }

    #[test]
    fn what_a_row_offers() {
        let (local, posted) = (row(None), row(Some("p")));
        let language = PackKind::Language;
        assert_eq!(of(&shown(language, &local, true, true)), [false, true, false, false]);
        assert_eq!(of(&shown(language, &local, true, false)), [false, false, false, false]);
        assert_eq!(of(&shown(language, &posted, true, true)), [true, false, false, true]);
        assert_eq!(of(&shown(language, &posted, true, false)), [true, false, true, false]);
        assert_eq!(of(&shown(language, &posted, false, true)), [true, false, true, false]);
        let labels = PackKind::KeyLabels;
        assert_eq!(of(&shown(labels, &local, true, false)), [false, true, false, false]);
        assert!(!shown(labels, &local, true, false).write);
        assert_eq!(of(&shown(labels, &posted, false, true)), [true, false, true, false]);
        let builtin = PackRow { builtin: true, ..row(None) };
        assert_eq!(of(&shown(labels, &builtin, true, true)), [false, false, false, false]);
        assert_eq!(of(&shown(language, &builtin, true, true)), [false, false, false, false]);
    }
}
