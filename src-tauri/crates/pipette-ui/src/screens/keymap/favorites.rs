// SPDX-License-Identifier: GPL-2.0-or-later
//! The favorites column beside an entry dialog or the macro editor
//! (`FavoriteStoreContent.tsx`), without its Hub rows: the edited entry is
//! saved under a label, and the saved ones are loaded into the dialog,
//! renamed, deleted after a confirmation, exported and imported.

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, FontWeight, IntoElement, Render, SharedString, Subscription, Task,
    TestSupportExt as _, Window, div,
};

use crate::components::{Button, ButtonVariant, TextInput};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_SM, LINE_XS, TEXT_2XS, TEXT_SM, TEXT_XS, rem, space};
use crate::screens::post_row::{PostRowEvent, post_row};
use crate::screens::tracked::tracked;
use crate::state::favorites::{Favorite, FavoritesModel};
use crate::state::hub::favorites::{FavoriteAction, ask_upload};
use crate::theme::ActivePalette as _;

/// The longest label a favorite takes.
const MAX_LABEL: usize = 200;
/// How long "Imported" and "Exported" stay.
const FLASH: Duration = Duration::from_secs(2);

pub(super) struct Rename {
    pub(super) id: String,
    /// The label the entry had when the rename started.
    old: String,
    pub(super) input: Entity<InputState>,
    _events: Subscription,
}

pub(super) struct FavoritesPanel {
    pub(super) model: Entity<FavoritesModel>,
    label: Entity<InputState>,
    pub(super) rename: Option<Rename>,
    /// The entry whose delete is to be confirmed.
    pub(super) confirm: Option<String>,
    /// The entry whose post's removal is to be confirmed.
    hub_confirm: Option<String>,
    saved_seen: u64,
    exported_seen: u64,
    imported_seen: u64,
    exported_flash: Option<Task<()>>,
    imported_flash: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

fn typed(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().trim().chars().take(MAX_LABEL).collect()
}

fn section_header(label: SharedString, count: Option<usize>, cx: &App) -> impl IntoElement + use<> {
    let palette = cx.palette();
    div()
        .mb(rem(10.))
        .flex()
        .items_center()
        .gap(space(2.))
        .child(
            tracked(&label.to_uppercase(), rem(1.))
                .text_size(TEXT_2XS)
                .font_weight(FontWeight::BOLD)
                .text_color(palette.content_muted),
        )
        .children(count.map(|count| {
            div()
                .rounded_full()
                .px(space(1.5))
                .py(rem(1.))
                .bg(palette.surface_dim)
                .text_size(TEXT_2XS)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.content_muted)
                .child(count.to_string())
        }))
        .child(div().flex_1().h(rem(1.)).bg(palette.edge))
}

impl FavoritesPanel {
    pub(super) fn new(model: Entity<FavoritesModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = cx.t("common.labelPlaceholder");
        let label = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let events = cx.subscribe_in(&label, window, |this, _, event: &InputEvent, _, cx| match event {
            InputEvent::PressEnter { .. } => this.submit(cx),
            InputEvent::Change => cx.notify(),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        let observe = cx.observe_in(&model, window, Self::follow);
        Self {
            model,
            label,
            rename: None,
            confirm: None,
            hub_confirm: None,
            saved_seen: 0,
            exported_seen: 0,
            imported_seen: 0,
            exported_flash: None,
            imported_flash: None,
            _subscriptions: [events, observe],
        }
    }

    fn follow(&mut self, model: Entity<FavoritesModel>, window: &mut Window, cx: &mut Context<Self>) {
        let model = model.read(cx);
        let (saved, exported, imported) = (model.saved(), model.exported_current(), model.imported_current());
        let entries = model.entries().clone();
        // What was asked about an entry that is gone goes with it.
        let gone = |id: &str| !entries.iter().any(|e| e.id == id);
        if self.confirm.as_deref().is_some_and(gone) {
            self.confirm = None;
        }
        if self.rename.as_ref().is_some_and(|r| gone(&r.id)) {
            self.rename = None;
        }
        // The label typed goes once it is stored.
        if saved != self.saved_seen {
            self.saved_seen = saved;
            self.label.update(cx, |input, cx| input.set_value("", window, cx));
        }
        if exported != self.exported_seen {
            self.exported_seen = exported;
            self.exported_flash = Some(Self::flash(cx, |this| this.exported_flash = None));
        }
        if imported != self.imported_seen {
            self.imported_seen = imported;
            self.imported_flash = Some(Self::flash(cx, |this| this.imported_flash = None));
        }
        cx.notify();
    }

    /// What the Hub row of the favorite `entry` draws; nothing while the Hub
    /// is not ready.
    pub(super) fn hub_row(&self, entry: &Favorite, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows = self.model.read(cx).hub_rows(cx)?;
        let confirming = self.hub_confirm.as_deref() == Some(entry.id.as_str());
        let (id, this) = (entry.id.clone(), cx.entity());
        let on = move |event: PostRowEvent, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.hub_asked(&id, event, cx));
        };
        Some(post_row(&entry.id, entry.link.as_ref(), &rows, confirming, on, cx))
    }

    fn hub_asked(&mut self, id: &str, event: PostRowEvent, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let (hub, ty, protocol) = (model.hub(), model.ty(), model.vial_protocol());
        let link = model.entries().iter().find(|entry| entry.id == id).and_then(|entry| entry.link.clone());
        match event {
            PostRowEvent::AskRemove => self.hub_confirm = Some(id.to_owned()),
            PostRowEvent::Keep => self.hub_confirm = None,
            PostRowEvent::Remove => {
                self.hub_confirm = None;
                hub.update(cx, |hub, cx| hub.run_favorite(ty, id, protocol, FavoriteAction::Remove, cx));
            }
            PostRowEvent::Upload => ask_upload(hub, ty, id.to_owned(), protocol, None, cx),
            PostRowEvent::Update => {
                if let Some(link) = link {
                    ask_upload(hub, ty, id.to_owned(), protocol, Some(&link), cx);
                }
            }
        }
        cx.notify();
    }

    fn flash(cx: &mut Context<Self>, end: fn(&mut Self)) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH).await;
            let _ = this.update(cx, |this, cx| {
                end(this);
                cx.notify();
            });
        })
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let label = typed(&self.label, cx);
        self.model.update(cx, |model, cx| model.save(&label, cx));
    }

    pub(super) fn start_rename(&mut self, entry: &Favorite, window: &mut Window, cx: &mut Context<Self>) {
        // The one being typed is replaced before it hears that it lost the
        // focus.
        if let Some(open) = self.rename.as_ref().map(|r| r.id.clone()) {
            self.commit_rename(&open, cx);
        }
        let value = entry.label.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let id = entry.id.clone();
        let events = cx.subscribe_in(&input, window, move |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_rename(&id, cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.rename = Some(Rename { id: entry.id.clone(), old: entry.label.clone(), input, _events: events });
        cx.notify();
    }

    /// An empty or unchanged label changes nothing.
    fn commit_rename(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(rename) = self.rename.take_if(|r| r.id == id) else { return };
        let label = typed(&rename.input, cx);
        if !label.is_empty() && label != rename.old {
            self.model.update(cx, |model, cx| model.rename(id, &label, cx));
        }
        cx.notify();
    }

    /// The label box with Save, and the export and import of the edited entry.
    fn current(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let model = self.model.read(cx);
        let (saving, can_save, error) = (model.saving(), model.can_save(), model.error());
        let empty = typed(&self.label, cx).is_empty();
        let input = TextInput::new("favorite-store-save-input", &self.label, cx.t("common.labelPlaceholder"));
        let save = Button::new("favorite-store-save-submit", cx.t("common.save"))
            .variant(ButtonVariant::Primary)
            .disabled(saving || !can_save || empty)
            .on_click(cx.listener(|this, _, _, cx| this.submit(cx)));
        let note = |id: &'static str, key: &str, cx: &App| {
            div()
                .id(id)
                .test_support()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.palette().success)
                .child(cx.t(key))
        };
        let file = |id: &'static str, key: &str, export: bool, cx: &mut Context<Self>| {
            Button::new(id, cx.t(key)).variant(ButtonVariant::RowPlain).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.model.update(cx, |model, cx| {
                        if export {
                            model.export_current(cx);
                        } else {
                            model.import_current(cx);
                        }
                    });
                },
            ))
        };
        let error = error.map(|key| {
            let text = cx.t(key);
            div()
                .id("favorite-store-error")
                .role(gpui_kit::Role::Status)
                .aria_label(text.clone())
                .test_support()
                .mt(space(2.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.danger)
                .child(text)
        });
        let files = div()
            .flex()
            .items_center()
            .gap(space(1.))
            .mt(space(2.))
            .children(
                self.imported_flash.as_ref().map(|_| note("favorite-store-imported", "common.imported", cx)),
            )
            .children(
                self.exported_flash.as_ref().map(|_| note("favorite-store-exported", "common.exported", cx)),
            )
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .gap(space(1.))
                    .child(file("favorite-store-import-current", "favoriteStore.importCurrent", false, cx))
                    .child(
                        file("favorite-store-export-current", "favoriteStore.exportCurrent", true, cx)
                            .disabled(!can_save),
                    ),
            );
        div()
            .flex_shrink_0()
            .px(space(5.))
            .border_l(rem(1.))
            .border_color(palette.edge)
            .child(
                div()
                    .pt(space(4.))
                    .child(section_header(cx.t("favoriteStore.saveCurrentState"), None, cx))
                    .child(
                        div()
                            .flex()
                            .gap(space(2.))
                            .child(div().flex_1().min_w_0().child(input))
                            .child(div().flex_shrink_0().child(save)),
                    )
                    .child(files)
                    .children(error),
            )
            .into_any_element()
    }

    /// The heading and the saved entries, which scroll.
    fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let model = self.model.read(cx);
        let (entries, busy) = (model.entries().clone(), model.transferring());
        let heading = div()
            .flex_shrink_0()
            .px(space(5.))
            .pt(space(5.))
            .border_l(rem(1.))
            .border_color(palette.edge)
            .child(section_header(cx.t("common.synced"), Some(entries.len()), cx));
        let body = if entries.is_empty() {
            div()
                .id("favorite-store-empty")
                .test_support()
                .py(space(4.))
                .text_center()
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .text_color(palette.content_muted)
                .child(cx.t("favoriteStore.noSaved"))
                .into_any_element()
        } else {
            let cards: Vec<_> = entries.iter().map(|entry| self.entry(entry, busy, cx)).collect();
            div().flex().flex_col().gap(space(1.5)).children(cards).into_any_element()
        };
        let scroll = div()
            .id("favorite-store-list")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(space(5.))
            .pb(space(5.))
            .border_l(rem(1.))
            .border_color(palette.edge)
            .child(body);
        div().flex().flex_col().flex_1().min_h_0().child(heading).child(scroll).into_any_element()
    }

    /// The import of a file into the store and the export of all entries.
    fn footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let model = self.model.read(cx);
        let (imported, busy) = (model.imported(), model.transferring());
        let result = imported.map(|(imported, skipped)| {
            let count = Args::new().with("imported", imported as f64).with("skipped", skipped as f64);
            let text = if imported == 0 {
                cx.t("favoriteStore.importEmpty")
            } else if skipped > 0 {
                cx.t_args("favoriteStore.importPartial", &count)
            } else {
                cx.t_args("favoriteStore.importSuccess", &count)
            };
            div()
                .id("favorite-store-import-result")
                .role(gpui_kit::Role::Status)
                .aria_label(text.clone())
                .test_support()
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .text_color(palette.accent)
                .child(text)
        });
        let button = |id: &'static str, key: &str, export: bool, cx: &mut Context<Self>| {
            Button::new(id, cx.t(key)).variant(ButtonVariant::FileAction).disabled(busy).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |model, cx| {
                        if export {
                            model.export_saved(None, cx);
                        } else {
                            model.import_all(cx);
                        }
                    });
                }),
            )
        };
        let import = button("favorite-store-import-btn", "favoriteStore.import", false, cx);
        let export = button("favorite-store-export-btn", "favoriteStore.exportAll", true, cx);
        div()
            .relative()
            .flex_shrink_0()
            .px(space(5.))
            .py(space(3.))
            .child(div().absolute().left_0().top_0().h_1_2().w(rem(1.)).bg(palette.edge))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space(2.))
                    .children(result)
                    .child(div().ml_auto().flex().items_center().gap(space(2.)).child(import).child(export)),
            )
            .into_any_element()
    }
}

impl Render for FavoritesPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (current, list, footer) = (self.current(cx), self.list(cx), self.footer(cx));
        div()
            .id("favorite-store-content")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(current)
            .child(list)
            .child(footer)
    }
}
