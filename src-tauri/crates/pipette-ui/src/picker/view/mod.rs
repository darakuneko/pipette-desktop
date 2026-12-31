// SPDX-License-Identifier: GPL-2.0-or-later
//! The tabbed keycode picker (TabbedKeycodes.tsx).
//!
//! The owner keeps an `Entity<Picker>`, gives it [`PickerProps`] and
//! subscribes to [`PickerEvent`]s. The picker holds only what the user does in
//! it: the chosen tab, scroll positions, the tab reorder mode and its hover
//! bubbles. It fills the room its parent gives it; each tab scrolls on its own.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    KeystrokeEvent, Render, SharedString, StyleRefinement, Subscription, TestSupportExt as _, Window, div,
};
use pipette_keycodes::Keycode;

use super::bubbles::{EntryBubble, KeycodeBubble};
use super::categories::{BASIC_TAB, ViewType};
use super::content::{Face, TabEntry, effective_tab, visible_tabs};
use super::pane::Pane;
use super::tab_bar::Reorder;
use super::tab_order::{KEYBOARD_TAB, project_visible, resolve_full_order};
use crate::components::{RemStyled as _, Select, SelectKind, SelectOption, cached_view};
use crate::i18n::Translate as _;
use crate::keyboard::ClickModifiers;
use crate::metrics::{LINE_XS, RADIUS_XL, TEXT_XS, space};
use crate::theme::ActivePalette as _;

/// A double click right after the picker appears is taken for the second
/// click of one made before it was there.
const DOUBLE_CLICK_GUARD: Duration = Duration::from_millis(400);

mod props;

pub use props::{Footer, PickerEvent, PickerProps};

pub struct Picker {
    id: ElementId,
    pub(super) props: Rc<PickerProps>,
    /// The tab the user chose last, which may not be offered now.
    chosen: SharedString,
    panes: HashMap<SharedString, Entity<Pane>>,
    pane_width: f64,
    keycode_bubble: Entity<KeycodeBubble>,
    entry_bubble: Entity<EntryBubble>,
    pub(super) focus: FocusHandle,
    /// The focus is here while the view select has it: its keys are its own.
    select_scope: FocusHandle,
    pub(super) reorder: Reorder,
    shown: SharedString,
    created: Instant,
    _keys: Subscription,
}

impl EventEmitter<PickerEvent> for Picker {}

impl Focusable for Picker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Picker {
    pub fn new(
        id: impl Into<ElementId>,
        props: PickerProps,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let id = id.into();
        let source = props.entry_source();
        let keycode_bubble = cx.new(|_| KeycodeBubble::new("keycode-bubble"));
        let entry_bubble = cx.new(|_| EntryBubble::new("entry-hover-bubble", source));
        let this = cx.weak_entity();
        let window_id = window.window_handle().window_id();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle().window_id() == window_id {
                this.update(cx, |this, cx| this.key(event, window, cx)).ok();
            }
        });
        let mut picker = Self {
            id,
            props: Rc::new(props),
            chosen: BASIC_TAB.into(),
            panes: HashMap::new(),
            pane_width: 0.,
            keycode_bubble,
            entry_bubble,
            focus: cx.focus_handle(),
            select_scope: cx.focus_handle(),
            reorder: Reorder::default(),
            shown: BASIC_TAB.into(),
            created: cx.background_executor().now(),
            _keys: keys,
        };
        picker.shown = picker.effective();
        picker
    }

    /// Gives `report` the ends of what is still open when `picker` is
    /// released, which a released picker can no longer send as events. Call it
    /// once for each picker whose owner has to know them.
    pub fn report_release(
        picker: &Entity<Self>,
        cx: &mut App,
        report: impl Fn(PickerEvent, &mut App) + 'static,
    ) {
        cx.observe_release(picker, move |picker, cx| {
            if picker.reorder.active {
                report(PickerEvent::ReorderModeChanged(false), cx);
            }
            if picker.shown == KEYBOARD_TAB {
                report(PickerEvent::KeyboardTabShown(false), cx);
            }
        })
        .detach();
    }

    pub fn props(&self) -> &PickerProps {
        &self.props
    }

    pub fn set_props(&mut self, props: PickerProps, cx: &mut Context<Self>) {
        let source = props.entry_source();
        self.props = Rc::new(props);
        for pane in self.panes.values() {
            let props = self.props.clone();
            pane.update(cx, |pane, cx| pane.set_props(props, cx));
        }
        self.entry_bubble.update(cx, |bubble, cx| bubble.set_source(source, cx));
        if !self.props.reorderable {
            self.leave_reorder(cx);
            self.reorder = Reorder::default();
        }
        self.follow_tab(cx);
        cx.notify();
    }

    /// The tab on screen.
    pub fn tab(&self) -> &SharedString {
        &self.shown
    }

    /// The tabs offered, in the order shown.
    pub fn tabs(&self) -> Vec<String> {
        let mut ids: Vec<&str> =
            visible_tabs(&self.props.content_options()).iter().map(|tab| tab.id).collect();
        if self.props.has_keyboard_tab() {
            ids.push(KEYBOARD_TAB);
        }
        let full = resolve_full_order(self.props.tab_order.as_deref().map(Vec::as_slice));
        project_visible(&ids, &full)
    }

    /// The bubble of the key under the pointer.
    pub fn keycode_bubble(&self) -> &Entity<KeycodeBubble> {
        &self.keycode_bubble
    }

    /// The bubble of the entry under the pointer.
    pub fn entry_bubble(&self) -> &Entity<EntryBubble> {
        &self.entry_bubble
    }

    /// How often the content of the shown tab was rendered.
    pub fn pane_renders(&self, cx: &App) -> u64 {
        self.panes.get(&self.shown).map_or(0, |pane| pane.read(cx).renders())
    }

    pub(super) fn set_pane_width(&mut self, width: f64) {
        self.pane_width = width;
    }

    fn visible(&self) -> Vec<TabEntry> {
        visible_tabs(&self.props.content_options())
    }

    fn effective(&self) -> SharedString {
        let tabs = self.visible();
        effective_tab(&self.chosen, &tabs, self.props.has_keyboard_tab()).to_owned().into()
    }

    /// Closes the bubbles and tells the owner when the tab on screen changed.
    fn follow_tab(&mut self, cx: &mut Context<Self>) {
        let shown = self.effective();
        if shown == self.shown {
            return;
        }
        let keyboard = |tab: &SharedString| tab == KEYBOARD_TAB;
        if keyboard(&shown) != keyboard(&self.shown) {
            cx.emit(PickerEvent::KeyboardTabShown(keyboard(&shown)));
        }
        self.shown = shown;
        self.hide_bubbles(cx);
    }

    fn hide_bubbles(&mut self, cx: &mut Context<Self>) {
        self.keycode_bubble.update(cx, |bubble, cx| bubble.hide(cx));
        self.entry_bubble.update(cx, |bubble, cx| bubble.hide(cx));
    }

    /// The user chose the tab `id`.
    pub fn select_tab(&mut self, id: impl Into<SharedString>, cx: &mut Context<Self>) {
        cx.emit(PickerEvent::TabChanged);
        self.chosen = id.into();
        self.hide_bubbles(cx);
        self.follow_tab(cx);
        cx.notify();
    }

    pub(super) fn click(&mut self, face: &Face, modifiers: ClickModifiers, cx: &mut Context<Self>) {
        let modified = modifiers.ctrl || modifiers.shift;
        let selects = self.props.multi_select && (modified || self.props.selecting);
        if !selects {
            cx.emit(PickerEvent::Picked(face.keycode.clone()));
            return;
        }
        if modified && !self.props.selecting {
            cx.emit(PickerEvent::Background);
        }
        let code = self.props.table.deserialize(&face.keycode.qmk_id);
        let numbers = self.tab_numbers();
        let ClickModifiers { ctrl, shift } = modifiers;
        cx.emit(PickerEvent::MultiSelect { index: face.index, code, ctrl, shift, numbers });
    }

    fn tab_numbers(&self) -> Arc<[i64]> {
        let options = self.props.content_options();
        super::content::tab_content(&options, &self.shown, self.pane_width).numbers.into()
    }

    pub(super) fn double_click(&mut self, keycode: &Arc<Keycode>, cx: &mut Context<Self>) {
        let age = cx.background_executor().now().saturating_duration_since(self.created);
        if age >= DOUBLE_CLICK_GUARD {
            cx.emit(PickerEvent::DoublePicked(keycode.clone()));
        }
    }

    /// A tap dance or macro tile picks without multi-selection or the guard.
    pub(super) fn pick_entry(&mut self, keycode: &Arc<Keycode>, clicks: usize, cx: &mut Context<Self>) {
        cx.emit(PickerEvent::Picked(keycode.clone()));
        if clicks == 2 {
            cx.emit(PickerEvent::DoublePicked(keycode.clone()));
        }
    }

    /// Enter confirms, unless it belongs to an input, to the view select or to
    /// a control outside the picker.
    fn key(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if !self.focus.is_rendered(window) {
            return;
        }
        if self.reorder_key(key, window, cx) {
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if key != "enter" || window.context_stack().iter().any(|context| context.contains("Input")) {
            return;
        }
        if self.select_scope.contains_focused(window, cx) {
            return;
        }
        let ours = window.focused(cx).is_none_or(|focused| {
            self.focus.contains(&focused, window) || focused.contains(&self.focus, window)
        });
        if ours {
            window.prevent_default();
            cx.stop_propagation();
            cx.emit(PickerEvent::Confirm);
        }
    }

    fn pane(&mut self, tab: &SharedString, cx: &mut Context<Self>) -> Entity<Pane> {
        if let Some(pane) = self.panes.get(tab) {
            return pane.clone();
        }
        let picker = cx.weak_entity();
        let (props, width) = (self.props.clone(), self.pane_width);
        let (keycode_bubble, entry_bubble) = (self.keycode_bubble.clone(), self.entry_bubble.clone());
        let name = tab.clone();
        let pane = cx.new(|_| Pane::new(name, picker, props, width, keycode_bubble, entry_bubble));
        self.panes.insert(tab.clone(), pane.clone());
        pane
    }

    fn bottom_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selector = self.shown == BASIC_TAB && self.props.view_selectable;
        if !self.props.show_hint && !selector {
            return None;
        }
        let muted = cx.palette().content_muted;
        let hint = self.props.show_hint.then(|| {
            div()
                .min_w_0()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(muted)
                .child(cx.t("editor.keymap.pickerHint"))
        });
        let select = selector.then(|| {
            let options: Vec<SelectOption> = ViewType::ALL
                .iter()
                .map(|view| SelectOption::new(view.id(), cx.t(view.label_key())))
                .collect();
            let this = cx.entity().downgrade();
            div()
                .id("picker-view-scope")
                .track_focus(&self.select_scope)
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    Select::new(
                        "picker-view",
                        cx.t("editorSettings.basicViewType"),
                        options,
                        self.props.view.id(),
                    )
                    .kind(SelectKind::Footer)
                    .on_change(move |value, _, cx| {
                        if let Some(view) = ViewType::from_id(value) {
                            this.update(cx, |_, cx| cx.emit(PickerEvent::ViewChanged(view))).ok();
                        }
                    }),
                )
        });
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .map(|this| if self.props.show_hint { this.justify_between() } else { this.justify_end() })
                .gap(space(2.))
                .px(space(3.))
                .pb(space(1.5))
                .children(hint)
                .children(select)
                .into_any_element(),
        )
    }
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let shown = self.shown.clone();
        super::tab_bar::end_when_left(self, window, cx);
        let bar = self.tab_bar(window, cx);
        let content = if shown == KEYBOARD_TAB {
            self.props
                .keyboard_tab
                .clone()
                .map(|view| div().size_full().flex().flex_col().child(view).into_any_element())
        } else {
            let pane = self.pane(&shown, cx);
            Some(cached_view(&pane, StyleRefinement::default().size_full(), window))
        };
        let footer = self.props.footers.get(shown.as_ref()).cloned().map(|footer| {
            div()
                .id("picker-footer")
                .test_support()
                .flex_shrink_0()
                .px(space(3.))
                .py(space(2.))
                .border_top_rem(1.)
                .border_color(palette.edge_subtle)
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(footer(window, cx))
        });
        let bottom = self.bottom_row(cx);

        div()
            .id(self.id.clone())
            .test_support()
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(RADIUS_XL)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.picker_bg)
            .text_color(palette.content)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Background)))
            .child(bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(div().flex_1().min_h_0().p(space(2.)).children(content))
                    .children(footer)
                    .children(bottom),
            )
            .child(self.keycode_bubble.clone())
            .child(self.entry_bubble.clone())
    }
}
