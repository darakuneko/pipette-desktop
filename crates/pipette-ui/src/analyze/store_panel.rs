// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved search conditions of a keyboard (AnalyzeFilterStorePanel.tsx),
//! in a panel over the right of the pane. It lists, renames and deletes them
//! itself; saving, loading and exporting are asked of the screen, which holds
//! the conditions.

mod entry;
mod errors;
mod hub;
mod writes;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    App, AppContext as _, Bounds, Context, DispatchPhase, Entity, EventEmitter, FontWeight,
    InteractiveElement as _, IntoElement, MouseDownEvent, ParentElement as _, Pixels, Render, Styled as _,
    Subscription, Task, TestSupportExt as _, WeakEntity, Window, canvas, div,
};
use pipette_stats::LocalZone;

use super::ports::{SavedCondition, SavedConditions};
use crate::components::{RemStyled as _, modal_open};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, RADIUS_LG, TEXT_XS, rem, space};
use crate::state::hub::analyze::AnalyzeRows;
use crate::state::hub::replace::HubLink;
use crate::theme::ActivePalette as _;

/// Closes the panel on a press on a modal over it. Its buttons may lie within
/// the panel's bounds, but the press is outside the panel, as the shipped
/// app's page has it.
fn over_modals(panel: WeakEntity<StorePanel>, toggle: Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    let listen = move |_: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture
                && modal_open(window, cx)
                && !toggle.get().contains(&event.position)
            {
                // Gone only while the window closes.
                let _ = panel.update(cx, |_, cx| cx.emit(StoreEvent::Close));
            }
        });
    };
    canvas(|_, _, _| {}, listen).absolute().size_0()
}

/// The narrowest the panel is.
const WIDTH: f32 = 320.;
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
    /// The screen has the shown keyboard's conditions: they can be saved,
    /// loaded and exported.
    ready: bool,
    entries: Vec<SavedCondition>,
    label: Entity<InputState>,
    /// The label asks to take the place of this entry.
    overwrite: Option<String>,
    rename: Option<Rename>,
    deleting: Option<String>,
    saving: bool,
    loading: bool,
    saved_flash: Option<Task<()>>,
    /// The key of what the last write or load failed with.
    error: Option<&'static str>,
    /// The save box is to be emptied.
    emptying: bool,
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
            ready: false,
            entries: Vec::new(),
            label,
            overwrite: None,
            rename: None,
            deleting: None,
            saving: false,
            loading: false,
            saved_flash: None,
            error: None,
            emptying: false,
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
        self.error = None;
        self.read(cx);
        cx.notify();
    }

    pub fn set_ready(&mut self, ready: bool, cx: &mut Context<Self>) {
        if self.ready != ready {
            self.ready = ready;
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
}

impl Render for StorePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.emptying) {
            self.label.update(cx, |input, cx| input.set_value("", window, cx));
        }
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
                .children(self.error_banner(cx))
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
            // As wide as its longest line (`w-fit min-w-80`).
            .min_w(rem(WIDTH))
            .rounded_l(RADIUS_LG)
            .border_l_1()
            .border_color(palette.edge_subtle)
            .bg(palette.surface_alt)
            .shadow_lg()
            .on_mouse_down_out({
                let toggle = Rc::clone(&toggle);
                cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                    if !toggle.get().contains(&event.position) {
                        cx.emit(StoreEvent::Close);
                    }
                })
            })
            .child(over_modals(cx.entity().downgrade(), toggle))
            .child(tab)
            .child(body)
    }
}
