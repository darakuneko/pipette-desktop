// SPDX-License-Identifier: GPL-2.0-or-later
//! The frame of a pack window (PackManagerModal.tsx) and what its rows do:
//! rename in place, drag, delete once confirmed.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, IntoElement, Render, ScrollHandle, SharedString,
    Subscription, TestSupportExt as _, Window, div,
};
use pipette_i18n::Args;

use crate::components::{
    Banner, BannerTone, Button, ButtonVariant, ERROR_DISMISS, Modal, ModalHeader, ModalHeaderStyle,
    ModalHeight, RemStyled as _, TabBar, TabStyle, with_scrollbar,
};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, MODAL_LG, RADIUS, TEXT_SM, TEXT_XS, space};
use crate::state::packs::{
    Failure, Feedback, Message, MissingKeys, Notice, PackKind, PackRow, PacksModel, SortDirection,
};
use crate::theme::ActivePalette as _;

/// The share of the window's height the frame takes (`h-modal-80vh`).
const HEIGHT: f32 = 0.8;
/// The longest names a language or theme pack and a key label take.
const PACK_NAME_LENGTH: usize = 64;
const LABEL_NAME_LENGTH: usize = 100;

/// The window asked to close.
pub(super) struct Closed;

pub(super) struct Rename {
    pub(super) id: String,
    old: String,
    pub(super) input: Entity<InputState>,
    _events: Subscription,
}

pub(super) struct PackWindow {
    pub(super) model: Entity<PacksModel>,
    pub(super) rename: Option<Rename>,
    /// The row asked to confirm its delete.
    pub(super) confirm: Option<String>,
    /// The order of the rows while one is dragged.
    pub(super) drag: Option<Vec<String>>,
    pub(super) missing: Option<MissingKeys>,
    /// The groups of missing keys that are open.
    pub(super) groups: Vec<String>,
    scroll: ScrollHandle,
    pub(super) hub_scroll: ScrollHandle,
    /// The Find on Hub tab is shown.
    hub_tab: bool,
    pub(super) search: Entity<InputState>,
    /// The row asked to confirm the removal of its post.
    pub(super) confirm_remove: Option<String>,
    _subscriptions: [Subscription; 4],
}

impl EventEmitter<Closed> for PackWindow {}

pub(super) fn message(message: &Message, cx: &App) -> SharedString {
    match message {
        Message::Key(key) => cx.t(key),
        Message::Text(text) => text.clone().into(),
    }
}

impl PackWindow {
    pub(super) fn new(kind: PackKind, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = PacksModel::new(kind, cx);
        let search = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = [
            cx.subscribe(&search, |this: &mut Self, search, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let text = search.read(cx).value().to_string();
                    this.model.update(cx, |model, cx| model.typed(&text, cx));
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.search_now(cx),
                InputEvent::Focus | InputEvent::Blur => {}
            }),
            cx.observe_in(&model, window, Self::follow),
            // A preview goes with the window, also while the model waits for
            // an answer.
            cx.on_release(|this: &mut Self, cx| {
                this.model.update(cx, |model, cx| model.stop_preview(cx));
            }),
            cx.subscribe(&model, |this: &mut Self, _, missing: &MissingKeys, cx| {
                this.missing = Some(missing.clone());
                this.groups.clear();
                cx.notify();
            }),
        ];
        Self {
            model,
            rename: None,
            confirm: None,
            drag: None,
            missing: None,
            groups: Vec::new(),
            scroll: ScrollHandle::new(),
            hub_scroll: ScrollHandle::new(),
            hub_tab: false,
            search,
            confirm_remove: None,
            _subscriptions: subscriptions,
        }
    }

    /// The prefix of the ids of this window's parts.
    pub(super) fn prefix(kind: PackKind) -> &'static str {
        match kind {
            PackKind::Language => "language-packs",
            PackKind::Theme => "theme-packs",
            PackKind::KeyLabels => "key-labels",
        }
    }

    /// The rows in the order shown.
    pub(super) fn rows(&self, cx: &App) -> Vec<PackRow> {
        let mut rows = self.model.read(cx).rows().to_vec();
        if let Some(order) = &self.drag {
            rows.sort_by_key(|row| order.iter().position(|id| *id == row.id).unwrap_or(order.len()));
        }
        rows
    }

    fn follow(&mut self, model: Entity<PacksModel>, _: &mut Window, cx: &mut Context<Self>) {
        let (kind, reveal) = model.update(cx, |model, _| (model.kind(), model.take_reveal()));
        let model = model.read(cx);
        let gone = |id: &str| !model.rows().iter().any(|row| row.id == id);
        // What was asked about a row that is gone goes with it.
        if self.confirm.as_deref().is_some_and(gone) {
            self.confirm = None;
        }
        if self.confirm_remove.as_deref().is_some_and(gone) {
            self.confirm_remove = None;
        }
        if model.importing() || self.rename.as_ref().is_some_and(|rename| gone(&rename.id)) {
            self.rename = None;
        }
        if let Some(id) = reveal
            && let Some(at) = self.rows(cx).iter().position(|row| row.id == id)
        {
            // The themes of the app are above the theme packs.
            self.scroll.scroll_to_item(at + usize::from(kind == PackKind::Theme));
        }
        cx.notify();
    }

    pub(super) fn start_rename(&mut self, row: &PackRow, window: &mut Window, cx: &mut Context<Self>) {
        // The one being typed is replaced before it hears that it lost the
        // focus.
        self.commit_open(cx);
        let longest = match self.model.read(cx).kind() {
            PackKind::KeyLabels => LABEL_NAME_LENGTH,
            PackKind::Language | PackKind::Theme => PACK_NAME_LENGTH,
        };
        let value = row.name.clone();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(move |text, _| text.encode_utf16().count() <= longest)
                .default_value(value)
        });
        let id = row.id.clone();
        let events = cx.subscribe_in(&input, window, move |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_rename(&id, cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.rename = Some(Rename { id: row.id.clone(), old: row.name.clone(), input, _events: events });
        cx.notify();
    }

    /// An empty or unchanged name changes nothing.
    pub(super) fn commit_rename(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(rename) = self.rename.take_if(|rename| rename.id == id) else { return };
        let name = rename.input.read(cx).value().trim().to_owned();
        if !name.is_empty() && name != rename.old {
            self.model.update(cx, |model, cx| model.rename(id, &name, cx));
        }
        cx.notify();
    }

    /// What was typed is kept when the user goes on to something else.
    fn commit_open(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.rename.as_ref().map(|rename| rename.id.clone()) {
            self.commit_rename(&open, cx);
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.commit_open(cx);
        cx.emit(Closed);
    }

    /// The dragged row moves over the row `over`.
    pub(super) fn drag_over(&mut self, dragged: &str, over: &str, cx: &mut Context<Self>) {
        if dragged == over {
            return;
        }
        let order = self
            .drag
            .get_or_insert_with(|| self.model.read(cx).rows().iter().map(|row| row.id.clone()).collect());
        let at = |id: &str| order.iter().position(|row| row == id);
        let (Some(from), Some(to)) = (at(dragged), at(over)) else { return };
        let row = order.remove(from);
        order.insert(to, row);
        cx.notify();
    }

    /// Stores the order once the row has been let go, over a row or not.
    fn drag_ended(&mut self, cx: &mut Context<Self>) {
        if cx.has_active_drag() || self.drag.is_none() {
            return;
        }
        // Not while the window is being drawn.
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(order) = this.drag.take() {
                    this.model.update(cx, |model, cx| model.reorder(order, cx));
                }
            });
        })
        .detach();
    }

    fn header(&self, kind: PackKind, cx: &mut Context<Self>) -> ModalHeader {
        let (title, close) = match kind {
            PackKind::Language => ("i18n.modalTitle", "language-packs-modal-close"),
            PackKind::Theme => ("themePacks.title", "theme-packs-close"),
            PackKind::KeyLabels => ("keyLabels.title", "key-labels-modal-close"),
        };
        let this = cx.entity().downgrade();
        ModalHeader::new(cx.t(title), close, move |_, cx| {
            let _ = this.update(cx, Self::close);
        })
        .style(ModalHeaderStyle::Divided)
    }

    /// Installed, or Find on Hub.
    fn show_tab(&mut self, hub: bool, cx: &mut Context<Self>) {
        if self.hub_tab == hub {
            return;
        }
        self.commit_open(cx);
        self.confirm = None;
        self.confirm_remove = None;
        self.hub_tab = hub;
        self.model.update(cx, |model, cx| {
            if hub {
                model.show_hub(cx);
            } else {
                model.stop_preview(cx);
            }
        });
        cx.notify();
    }

    fn tabs(&self, kind: PackKind, cx: &mut Context<Self>) -> TabBar {
        let this = cx.entity().downgrade();
        TabBar::new(Self::prefix(kind), if self.hub_tab { "hub" } else { "installed" })
            .style(TabStyle::Pack)
            .tab("installed", cx.t("common.installed"))
            .tab("hub", cx.t("common.findOnHub"))
            .on_change(move |tab, _, cx| {
                let hub = tab.as_ref() == "hub";
                let _ = this.update(cx, |this, cx| this.show_tab(hub, cx));
            })
    }

    fn toolbar(&self, kind: PackKind, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let prefix = Self::prefix(kind);
        let id = |part: &str| SharedString::from(format!("{prefix}-{part}"));
        let model = self.model.read(cx);
        let (sort, sorting) = (model.sort(), model.sorting());
        let unusable = model.unusable().is_some();
        let (importing, pulling) = (model.importing(), model.pulling());
        let feedback = if importing {
            Some(cx.t("common.importing"))
        } else {
            model.feedback().map(|feedback| match feedback {
                Feedback::Imported(name) => {
                    cx.t_args("common.importedNamed", &Args::new().with("name", name.as_str()))
                }
                Feedback::Updated(name) => {
                    cx.t_args("common.updatedNamed", &Args::new().with("name", name.as_str()))
                }
                Feedback::Summary { success, failure } => {
                    let counts = Args::new()
                        .with("count", (success + failure) as f64)
                        .with("success", *success as f64)
                        .with("failure", *failure as f64);
                    cx.t_args("common.importSummary", &counts)
                }
            })
        };
        let arrow = match sort {
            SortDirection::Ascending => " ▲",
            SortDirection::Descending => " ▼",
            SortDirection::Free => "",
        };
        let name = cx.t("common.sortByName");
        let sort = Button::new(id("sort-button"), format!("{name}{arrow}"))
            .variant(ButtonVariant::PackToolbar)
            .aria_label(name)
            .pressed(sort != SortDirection::Free)
            .disabled(sorting || importing || unusable)
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |model, cx| model.toggle_sort(cx));
            }));
        let pull = (kind != PackKind::KeyLabels).then(|| {
            let label = if pulling { "common.pulling" } else { "common.pullFromCloud" };
            Button::new(id("pull-button"), cx.t(label))
                .variant(ButtonVariant::PackToolbar)
                .disabled(pulling || importing)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |model, cx| model.pull(cx));
                }))
        });
        let label = if kind == PackKind::KeyLabels { "keyLabels.import" } else { "i18n.import" };
        let import = Button::new(id("import-button"), cx.t(label))
            .variant(ButtonVariant::PackToolbar)
            .disabled(importing)
            .on_click(cx.listener(|this, _, _, cx| {
                this.commit_open(cx);
                this.model.update(cx, |model, cx| model.import(cx));
            }));
        let feedback = feedback.map(|text| {
            div()
                .id(id("import-feedback"))
                .role(gpui_kit::Role::Status)
                .aria_label(text.clone())
                .test_support()
                .truncate()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(palette.accent)
                .child(text)
        });
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(3.))
            .px(space(4.))
            .py(space(3.))
            .border_bottom_rem(1.)
            .border_color(palette.edge)
            .child(div().flex().min_w_0().items_center().gap(space(3.)).child(sort).children(feedback))
            .child(div().flex().flex_shrink_0().gap(space(2.)).children(pull).child(import))
            .into_any_element()
    }

    fn error(&self, kind: PackKind, cx: &mut Context<Self>) -> Option<AnyElement> {
        let text = match self.model.read(cx).notice()? {
            Notice::One(error) => message(error, cx),
            Notice::Import { not_saved, not_synced } => {
                let block =
                    |header: &str, failures: &[Failure]| {
                        (!failures.is_empty()).then(|| {
                            let count = Args::new().with("count", failures.len() as f64);
                            let mut lines = vec![cx.t_args(header, &count).to_string()];
                            lines.extend(failures.iter().map(|failure| {
                                format!("{}: {}", failure.file, message(&failure.reason, cx))
                            }));
                            lines.join("\n")
                        })
                    };
                let blocks = [
                    block("common.importBatchFailed", not_saved),
                    block("common.importBatchHubSyncFailed", not_synced),
                ];
                blocks.into_iter().flatten().collect::<Vec<_>>().join("\n\n").into()
            }
        };
        let id = SharedString::from(format!("{}-error", Self::prefix(kind)));
        let model = self.model.downgrade();
        let banner =
            Banner::new(id, BannerTone::Error, text).dismiss_after(ERROR_DISMISS).on_dismiss(move |_, cx| {
                let _ = model.update(cx, |model, cx| model.dismiss_notice(cx));
            });
        Some(
            div()
                .flex_shrink_0()
                .mx(space(4.))
                .my(space(2.))
                .rounded(RADIUS)
                .border_rem(1.)
                .border_color(cx.palette().danger)
                .overflow_hidden()
                .child(banner)
                .into_any_element(),
        )
    }

    /// That the stored list cannot be used, for as long as it cannot.
    fn unusable(&self, kind: PackKind, cx: &mut Context<Self>) -> Option<AnyElement> {
        let text = self.model.read(cx).unusable()?.to_owned();
        let id = SharedString::from(format!("{}-unreadable", Self::prefix(kind)));
        Some(div().flex_shrink_0().child(Banner::new(id, BannerTone::Error, text)).into_any_element())
    }

    fn list(&self, kind: PackKind, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let prefix = Self::prefix(kind);
        let rows = self.rows(cx);
        let mut children: Vec<AnyElement> = Vec::new();
        if kind == PackKind::Theme {
            children.push(self.builtin_themes(window, cx));
        }
        if rows.is_empty() && kind == PackKind::KeyLabels && self.model.read(cx).loaded() {
            children.push(
                div()
                    .py(space(6.))
                    .text_center()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content_secondary)
                    .child(cx.t("keyLabels.empty"))
                    .into_any_element(),
            );
        }
        children.extend(rows.iter().map(|row| self.row(row, cx)));
        let scroll = div()
            .id(SharedString::from(format!("{prefix}-list")))
            .test_support()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(space(2.))
            .px(space(4.))
            .py(space(2.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(children);
        with_scrollbar(SharedString::from(format!("{prefix}-scrollbar")).into(), &self.scroll, scroll)
            .into_any_element()
    }
}

impl Render for PackWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drag_ended(cx);
        let kind = self.model.read(cx).kind();
        let title = match kind {
            PackKind::Language => cx.t("i18n.modalTitle"),
            PackKind::Theme => cx.t("themePacks.title"),
            PackKind::KeyLabels => cx.t("keyLabels.title"),
        };
        let id = match kind {
            PackKind::Language => "language-packs-modal",
            PackKind::Theme => "theme-packs-modal",
            PackKind::KeyLabels => "key-labels-modal",
        };
        let this = cx.entity().downgrade();
        // The search bar stands where the toolbar of the installed packs is.
        let (bar, unusable, list) = if self.hub_tab {
            (self.search_bar(kind, cx), None, self.hub_list(kind, window, cx))
        } else {
            (self.toolbar(kind, cx), self.unusable(kind, cx), self.list(kind, window, cx))
        };
        let modal = Modal::new(id, title)
            .width(MODAL_LG)
            .height(ModalHeight::Fraction(HEIGHT))
            .bg(cx.palette().surface)
            .on_close(move |_, cx| {
                let _ = this.update(cx, Self::close);
            })
            .child(self.header(kind, cx))
            .child(self.tabs(kind, cx))
            .child(bar)
            .children(unusable)
            .children(self.error(kind, cx))
            .child(list);
        // The missing keys are drawn over the packs, on a layer of their own.
        div().child(modal).children(self.missing_keys(cx))
    }
}
