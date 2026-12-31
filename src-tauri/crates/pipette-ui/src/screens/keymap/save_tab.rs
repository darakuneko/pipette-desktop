// SPDX-License-Identifier: GPL-2.0-or-later
//! The Menu's Save tab (LayoutStoreContent.tsx, LayoutStoreEntry.tsx): save
//! the keymap under a label, export it, and the saved layouts with rename,
//! load and delete, each confirmed. While the Hub is ready each saved layout
//! shows its post.

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, FontWeight, IntoElement, Render, Subscription, Task, TestSupportExt as _, Window,
    div,
};
use pipette_session::Mode;
use pipette_stats::LocalZone;

use crate::components::{Button, ButtonVariant, Confirmed, RemStyled as _, TextInput};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS_LG, TEXT_2XS, TEXT_SM, TEXT_XS, rem, space};
use crate::screens::tracked::tracked;
use crate::state::hub::{self, HubModel};
use crate::state::{app_state, keeps_layouts};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The longest label.
const MAX_LABEL: usize = 200;
/// How long "Saved" and "Exported" stay.
const FLASH: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Confirm {
    Delete,
    Load,
}

pub(super) struct Rename {
    pub(super) id: String,
    /// The name the entry had when the rename started.
    old: String,
    pub(super) input: Entity<InputState>,
    _events: Subscription,
}

pub(super) struct SaveTab {
    label: Entity<InputState>,
    /// The loaded layout's label as last put into the box.
    loaded: String,
    /// The label asks to take the place of this entry.
    overwrite: Option<String>,
    pub(super) confirm: Option<(String, Confirm)>,
    pub(super) rename: Option<Rename>,
    pub(super) renamed: Confirmed<String>,
    pub(super) hub: Entity<HubModel>,
    /// The layout whose post's removal is to be confirmed.
    pub(super) hub_confirm: Option<String>,
    saved_seen: u64,
    exported_seen: u64,
    saved_flash: Option<Task<()>>,
    exported_flash: Option<Task<()>>,
    _subscriptions: [Subscription; 4],
}

/// `savedAt` as `formatDate` writes it, in the local time zone.
pub(super) fn date(text: &str) -> String {
    let zone = LocalZone::system();
    zone.parts(zone.date_parse(text)).map_or_else(
        || text.to_owned(),
        |p| format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", p.year, p.month, p.day, p.hour, p.minute, p.second),
    )
}

impl SaveTab {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = cx.t("common.labelPlaceholder");
        let loaded = app_state(cx).layouts.read(cx).loaded_label().to_owned();
        let value = loaded.clone();
        let label = cx.new(|cx| InputState::new(window, cx).default_value(value).placeholder(placeholder));
        let state = app_state(cx);
        let (layouts, session) = (state.layouts.clone(), state.session.clone());
        let (saved_seen, exported_seen) = (layouts.read(cx).saved(), layouts.read(cx).exported());
        let hub = hub::model(cx);
        let subscriptions = [
            cx.observe_in(&layouts, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.observe(&hub, |_, _, cx| cx.notify()),
            cx.subscribe_in(&label, window, |this, _, event: &InputEvent, window, cx| match event {
                // Typing drops the question about the entry of that name.
                InputEvent::Change => {
                    this.overwrite = None;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            }),
        ];
        Self {
            label,
            loaded,
            overwrite: None,
            confirm: None,
            rename: None,
            renamed: Confirmed::default(),
            hub,
            hub_confirm: None,
            saved_seen,
            exported_seen,
            saved_flash: None,
            exported_flash: None,
            _subscriptions: subscriptions,
        }
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let layouts = app_state(cx).layouts.clone();
        let layouts = layouts.read(cx);
        let (loaded, saved, exported) =
            (layouts.loaded_label().to_owned(), layouts.saved(), layouts.exported());
        let entries = layouts.entries().clone();
        // What was asked about an entry that is gone goes with it.
        let gone = |id: &str| !entries.iter().any(|e| e.id == id);
        if self.overwrite.as_deref().is_some_and(gone) {
            self.overwrite = None;
        }
        if self.confirm.as_ref().is_some_and(|(id, _)| gone(id)) {
            self.confirm = None;
        }
        if self.hub_confirm.as_deref().is_some_and(gone) {
            self.hub_confirm = None;
        }
        if self.rename.as_ref().is_some_and(|r| gone(&r.id)) {
            self.rename = None;
        }
        if loaded != self.loaded {
            self.loaded.clone_from(&loaded);
            self.label.update(cx, |input, cx| input.set_value(loaded, window, cx));
        }
        if saved != self.saved_seen {
            self.saved_seen = saved;
            self.saved_flash = Some(Self::flash(cx, |this| this.saved_flash = None));
        }
        if exported != self.exported_seen {
            self.exported_seen = exported;
            self.exported_flash = Some(Self::flash(cx, |this| this.exported_flash = None));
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

    fn typed(&self, cx: &App) -> String {
        self.label.read(cx).value().trim().chars().take(MAX_LABEL).collect()
    }

    /// Saves under the typed label; a label already used is asked about first.
    fn submit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let label = self.typed(cx);
        let layouts = app_state(cx).layouts.clone();
        if label.is_empty() || layouts.read(cx).saving() {
            return;
        }
        let same = layouts.read(cx).entries().iter().find(|e| e.label == label).map(|e| e.id.clone());
        if self.overwrite.is_none() && same.is_some() {
            self.overwrite = same;
            cx.notify();
            return;
        }
        let overwrite = self.overwrite.take();
        layouts.update(cx, |layouts, cx| layouts.save(&label, overwrite, cx));
        cx.notify();
    }

    /// Asks about an entry's load or delete; one question at a time.
    pub(super) fn ask(&mut self, confirm: Option<(String, Confirm)>, cx: &mut Context<Self>) {
        self.confirm = confirm;
        cx.notify();
    }

    pub(super) fn start_rename(
        &mut self,
        id: &str,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The one being typed is replaced before it hears that it lost the
        // focus.
        if let Some(open) = self.rename.as_ref().map(|r| r.id.clone()) {
            self.commit_rename(&open, cx);
        }
        let value = label.to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let entry = id.to_owned();
        let events = cx.subscribe_in(&input, window, move |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_rename(&entry, cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.rename = Some(Rename { id: id.to_owned(), old: label.to_owned(), input, _events: events });
        cx.notify();
    }

    /// An empty or unchanged label changes nothing.
    fn commit_rename(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(rename) = self.rename.take_if(|r| r.id == id) else { return };
        let name: String = rename.input.read(cx).value().trim().chars().take(MAX_LABEL).collect();
        if !name.is_empty() && name != rename.old {
            let layouts = app_state(cx).layouts.clone();
            layouts.update(cx, |layouts, cx| layouts.rename(id, &name, cx));
            self.renamed.mark(id.to_owned(), cx);
        }
        cx.notify();
    }

    /// The label box with Save, and the export of the keymap on screen.
    fn current(&self, keeps: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let layouts = app_state(cx).layouts.read(cx);
        let (saving, busy) = (layouts.saving(), layouts.busy());
        let empty = self.typed(cx).is_empty();
        let form = keeps.then(|| {
            let submit = cx.listener(|this, _, window, cx| this.submit(window, cx));
            let input =
                TextInput::new("layout-store-save-input", &self.label, cx.t("common.labelPlaceholder"))
                    .compact();
            let buttons = if self.overwrite.is_some() {
                vec![
                    Button::new("layout-store-overwrite-confirm", cx.t("layoutStore.confirmOverwrite"))
                        .variant(ButtonVariant::DangerXs)
                        .disabled(saving)
                        .on_click(submit)
                        .into_any_element(),
                    Button::new("layout-store-overwrite-cancel", cx.t("common.cancel"))
                        .variant(ButtonVariant::OutlineXs)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.overwrite = None;
                            cx.notify();
                        }))
                        .into_any_element(),
                ]
            } else {
                vec![
                    Button::new("layout-store-save-submit", cx.t("common.save"))
                        .variant(ButtonVariant::PrimaryXs)
                        .disabled(saving || empty)
                        .on_click(submit)
                        .into_any_element(),
                ]
            };
            div()
                .flex()
                .gap(space(2.))
                .child(div().flex_1().min_w_0().child(input))
                .children(buttons.into_iter().map(|b| div().flex_shrink_0().child(b)))
        });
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
        let exports = Self::export_buttons(
            "layout-store-current-export",
            |export, cx| {
                let layouts = app_state(cx).layouts.clone();
                layouts.update(cx, |layouts, cx| layouts.export(export, cx));
            },
            busy,
            cx,
        );
        let row = div()
            .flex()
            .items_center()
            .gap(space(1.))
            .when(keeps, |row| row.mt(space(2.)))
            .children(self.saved_flash.as_ref().map(|_| note("layout-store-saved", "common.saved", cx)))
            .children(
                self.exported_flash.as_ref().map(|_| note("layout-store-exported", "common.exported", cx)),
            )
            .child(div().ml_auto().flex().gap(space(1.)).children(exports));
        div().flex_shrink_0().pt(space(3.)).child(
            div()
                .rounded(RADIUS_LG)
                .border_rem(1.)
                .border_color(palette.edge)
                .bg(with_alpha(palette.surface, 0.2))
                .p(space(3.))
                .children(form)
                .child(row),
        )
    }

    /// The saved layouts under their heading.
    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let layouts = app_state(cx).layouts.read(cx);
        let (entries, loading, busy) = (layouts.entries().clone(), layouts.loading(), layouts.busy());
        let heading = div()
            .mb(rem(10.))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(space(2.))
            .child(
                tracked(&cx.t("common.synced").to_uppercase(), rem(1.))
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
                    .child(entries.len().to_string()),
            )
            .child(div().flex_1().h(rem(1.)).bg(palette.edge));
        let message = |id: &'static str, key: &str, cx: &App| {
            div()
                .id(id)
                .test_support()
                .py(space(4.))
                .text_center()
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .text_color(cx.palette().content_muted)
                .child(cx.t(key))
                .into_any_element()
        };
        let body = if loading {
            message("layout-store-loading", "common.loading", cx)
        } else if entries.is_empty() {
            message("layout-store-empty", "layoutStore.noSavedLayouts", cx)
        } else {
            let cards: Vec<_> = entries.iter().map(|entry| self.entry(entry, busy, cx)).collect();
            div()
                .id("layout-store-list")
                .test_support()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap(space(1.5))
                .overflow_y_scroll()
                .children(cards)
                .into_any_element()
        };
        div().flex().flex_col().flex_1().min_h_0().pt(space(3.)).child(heading).child(body)
    }
}

impl Render for SaveTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let state = app_state(cx);
        let mode = state.session.read(cx).snapshot().connection.mode().unwrap_or(Mode::Device);
        let keeps = keeps_layouts(mode);
        let layouts = state.layouts.read(cx);
        let status = if layouts.importing() {
            Some((palette.content_muted, "fileIO.importing"))
        } else {
            layouts.imported().then_some((palette.accent, "fileIO.importSuccess"))
        };
        let status = status.map(|(color, key)| {
            let text = cx.t(key);
            div()
                .id("layout-store-file-status")
                .role(gpui_kit::Role::Status)
                .aria_label(text.clone())
                .flex_shrink_0()
                .pt(space(3.))
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .test_support()
                .child(text)
        });
        let current = self.current(keeps, cx);
        let list = keeps.then(|| self.list(cx));
        div()
            .id("overlay-data-panel")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .px(space(4.))
            .pb(space(3.))
            .children(status)
            .child(current)
            .children(list)
    }
}
