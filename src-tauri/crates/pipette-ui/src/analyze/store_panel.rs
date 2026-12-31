// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved search conditions of a keyboard (AnalyzeFilterStorePanel.tsx),
//! in a panel over the right of the pane. It lists, renames and deletes them
//! itself; saving, loading and exporting are asked of the screen, which holds
//! the conditions.

mod hub;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, EventEmitter, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseDownEvent, ParentElement as _, Pixels, Render,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    TestSupportExt as _, Window, div,
};
use pipette_stats::LocalZone;
use pipette_stats::format::format_date;

use super::ports::{ConditionChange, ConditionError, SavedCondition, SavedConditions};
use crate::components::{Button, ButtonVariant, RemStyled as _, TextInput, Tooltip, modal_open};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS_LG, TEXT_2XS, TEXT_SM, TEXT_XS, rem, space};
use crate::state::hub::analyze::AnalyzeRows;
use crate::state::hub::replace::HubLink;
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The width of the panel, and of the text of an entry inside its padding.
const WIDTH: f32 = 320.;
const TEXT_WIDTH: f32 = 260.;
/// The longest label.
const MAX_LABEL: usize = 200;
/// How long "Saved" stays.
const FLASH: Duration = Duration::from_secs(2);

pub enum StoreEvent {
    /// Save the shown conditions under `label`, in the place of `replace`.
    Submit {
        label: String,
        replace: Option<String>,
    },
    Load(String),
    /// Load the condition and open the export of it.
    Export(String),
    /// Open the export of the shown conditions.
    ExportShown,
    /// Load the condition and open the upload of its post.
    Publish(String),
    /// Take the post of the condition off the Hub.
    Unpublish(String),
    /// A condition of `uid` that linked `link` was deleted.
    Deleted {
        uid: String,
        link: HubLink,
    },
    Close,
}

/// What a save writes: the text of the condition and the line under its label.
/// It is given the text the condition holds now, when it is overwritten.
pub type Written = Box<dyn FnOnce(Option<&str>) -> (String, String)>;

struct Rename {
    id: String,
    /// The label when the rename started.
    old: String,
    input: Entity<InputState>,
    _events: Subscription,
}

pub struct StorePanel {
    conditions: Arc<dyn SavedConditions>,
    zone: LocalZone,
    /// The bounds of the button that opens the panel, a press on which does
    /// not close it from outside.
    toggle: Rc<Cell<Bounds<Pixels>>>,
    uid: Option<String>,
    open: bool,
    /// Whether there is something to export.
    exportable: bool,
    entries: Vec<SavedCondition>,
    label: Entity<InputState>,
    /// The label asks to take the place of this entry.
    overwrite: Option<String>,
    rename: Option<Rename>,
    deleting: Option<String>,
    saving: bool,
    loading: bool,
    saved_flash: Option<Task<()>>,
    /// What the rows show of the Hub; `None` without one.
    hub: Option<AnalyzeRows>,
    /// The condition whose post's removal is to be confirmed.
    hub_confirm: Option<String>,
    listing: Option<Task<()>>,
    _events: [Subscription; 2],
}

impl EventEmitter<StoreEvent> for StorePanel {}

impl StorePanel {
    pub fn new(
        conditions: Arc<dyn SavedConditions>,
        zone: LocalZone,
        toggle: Rc<Cell<Bounds<Pixels>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = cx.t("common.labelPlaceholder");
        let label = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let typed = cx.subscribe_in(&label, window, |this, _, event: &InputEvent, _, cx| match event {
            // Typing drops the question about the entry of that name.
            InputEvent::Change => {
                this.overwrite = None;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => this.submit(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        // Escape closes the panel unless a field or a dialog takes it.
        let panel = cx.weak_entity();
        let window_id = window.window_handle().window_id();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape"
                || window.window_handle().window_id() != window_id
                || modal_open(window, cx)
            {
                return;
            }
            let Some(panel) = panel.upgrade() else { return };
            if !panel.read(cx).open || panel.read(cx).typing(window, cx) {
                return;
            }
            cx.stop_propagation();
            panel.update(cx, |_, cx| cx.emit(StoreEvent::Close));
        });
        Self {
            conditions,
            zone,
            toggle,
            uid: None,
            open: false,
            exportable: false,
            entries: Vec::new(),
            label,
            overwrite: None,
            rename: None,
            deleting: None,
            saving: false,
            loading: false,
            saved_flash: None,
            hub: None,
            hub_confirm: None,
            listing: None,
            _events: [typed, escape],
        }
    }

    fn typing(&self, window: &Window, cx: &App) -> bool {
        let focused = |input: &Entity<InputState>| {
            gpui_kit::Focusable::focus_handle(input.read(cx), cx).contains_focused(window, cx)
        };
        focused(&self.label) || self.rename.as_ref().is_some_and(|r| focused(&r.input))
    }

    /// Opens or closes the panel; an opened one reads its list again.
    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.open = open;
        if open {
            self.read(cx);
        }
        cx.notify();
    }

    /// Shows the conditions of another keyboard.
    pub fn set_keyboard(&mut self, uid: Option<String>, cx: &mut Context<Self>) {
        if self.uid == uid {
            return;
        }
        self.uid = uid;
        self.entries.clear();
        self.overwrite = None;
        self.rename = None;
        self.deleting = None;
        self.listing = None;
        self.read(cx);
        cx.notify();
    }

    pub fn set_exportable(&mut self, exportable: bool, cx: &mut Context<Self>) {
        if self.exportable != exportable {
            self.exportable = exportable;
            cx.notify();
        }
    }

    pub fn entry_of(&self, id: &str) -> Option<&SavedCondition> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// While a condition is read, its entries take no second load.
    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        self.loading = loading;
        cx.notify();
    }

    /// Reads the list; one that cannot be read shows what was there.
    pub fn read(&mut self, cx: &mut Context<Self>) {
        let Some(uid) = self.uid.clone() else { return };
        let answer = self.conditions.list(uid);
        self.listing = Some(cx.spawn(async move |this, cx| {
            let Ok(entries) = answer.await else { return };
            let _ = this.update(cx, |this, cx| {
                // What was asked about an entry that is gone goes with it.
                let gone = |id: &str| !entries.iter().any(|e| e.id == id);
                if this.overwrite.as_deref().is_some_and(gone) {
                    this.overwrite = None;
                }
                if this.deleting.as_deref().is_some_and(gone) {
                    this.deleting = None;
                }
                if this.rename.as_ref().is_some_and(|r| gone(&r.id)) {
                    this.rename = None;
                }
                this.entries = entries;
                cx.notify();
            });
        }));
    }

    fn change(
        &mut self,
        change: ConditionChange,
        done: impl FnOnce(&mut Self, Result<(), ConditionError>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(uid) = self.uid.clone() else { return };
        let answer = self.conditions.change(uid, change);
        cx.spawn(async move |this, cx| {
            let result = answer.await;
            let _ = this.update(cx, |this, cx| {
                done(this, result, cx);
                if result.is_ok() {
                    this.read(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Saves what `written` gives under `label`; `replace`'s text is read
    /// first, so that what this version does not read stays in it.
    pub fn save(&mut self, label: String, replace: Option<String>, written: Written, cx: &mut Context<Self>) {
        let Some(uid) = self.uid.clone() else { return };
        let previous = replace.clone().map(|id| self.conditions.load(uid, id));
        self.saving = true;
        let shown = self.uid.clone();
        cx.spawn(async move |this, cx| {
            let previous = match previous {
                Some(answer) => answer.await.ok(),
                None => None,
            };
            let _ = this.update(cx, |this, cx| {
                if this.uid != shown {
                    this.saving = false;
                    return;
                }
                let (json, summary) = written(previous.as_deref());
                let change = ConditionChange::Save { json, label, summary, replace };
                let done = |this: &mut Self, result: Result<(), ConditionError>, cx: &mut Context<Self>| {
                    this.saving = false;
                    if result.is_ok() {
                        this.flash(cx);
                    }
                };
                this.change(change, done, cx);
            });
        })
        .detach();
    }

    fn flash(&mut self, cx: &mut Context<Self>) {
        let label = self.label.clone();
        // The box is emptied for the next one.
        cx.defer(move |cx| {
            if let Some(window) = cx.active_window() {
                let _ = window.update(cx, |_, window, cx| {
                    label.update(cx, |input, cx| input.set_value("", window, cx));
                });
            }
        });
        self.saved_flash = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH).await;
            let _ = this.update(cx, |this, cx| {
                this.saved_flash = None;
                cx.notify();
            });
        }));
    }

    fn typed(&self, cx: &App) -> String {
        self.label.read(cx).value().trim().chars().take(MAX_LABEL).collect()
    }

    /// Asks for a save under the typed label; a label already used is asked
    /// about first.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let label = self.typed(cx);
        if label.is_empty() || self.saving {
            return;
        }
        let same = self.entries.iter().find(|e| e.label == label).map(|e| e.id.clone());
        if self.overwrite.is_none() && same.is_some() {
            self.overwrite = same;
            cx.notify();
            return;
        }
        let replace = self.overwrite.take();
        cx.emit(StoreEvent::Submit { label, replace });
        cx.notify();
    }

    fn start_rename(&mut self, id: &str, label: &str, window: &mut Window, cx: &mut Context<Self>) {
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
        let label: String = rename.input.read(cx).value().trim().chars().take(MAX_LABEL).collect();
        cx.notify();
        if label.is_empty() || label == rename.old {
            return;
        }
        let change = ConditionChange::Rename { id: rename.id, label };
        self.change(change, |_, _, _| {}, cx);
    }

    /// The label box with Save, and the export of the shown conditions.
    fn current(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
                .disabled(self.saving)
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
                    .disabled(self.saving || self.typed(cx).is_empty())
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
        let export = self.exportable.then(|| {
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
                .child(TextInput::new(part("rename-input"), &rename.input, cx.t("common.labelPlaceholder")))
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
                    .disabled(self.loading)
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
                // The tooltip around it takes its width from the text.
                .max_w(rem(TEXT_WIDTH))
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
        let export = self.exportable.then(|| {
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
            .children(self.post_row(entry, cx))
            .into_any_element()
    }

    /// The saved conditions under their heading.
    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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

impl Render for StorePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let tab = div()
            .flex()
            .flex_shrink_0()
            .justify_center()
            .py(space(1.5))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette.content)
            .border_bottom_rem(2.)
            .border_color(palette.accent)
            .child(cx.t("analyzeFilterStore.tabSave"));
        let body = match self.uid {
            Some(_) => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap(space(3.))
                .p(space(4.))
                .child(self.current(cx))
                .child(self.list(cx))
                .into_any_element(),
            None => div()
                .p(space(4.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_muted)
                .child(cx.t("analyzeFilterStore.selectKeyboard"))
                .into_any_element(),
        };
        let toggle = Rc::clone(&self.toggle);
        div()
            .id("analyze-filter-store-panel")
            .test_support()
            .occlude()
            .flex()
            .flex_col()
            .h_full()
            .w(rem(WIDTH))
            .rounded_l(RADIUS_LG)
            .border_l_1()
            .border_color(palette.edge_subtle)
            .bg(palette.surface_alt)
            .shadow_lg()
            .on_mouse_down_out(cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                if !toggle.get().contains(&event.position) {
                    cx.emit(StoreEvent::Close);
                }
            }))
            .child(tab)
            .child(body)
    }
}
