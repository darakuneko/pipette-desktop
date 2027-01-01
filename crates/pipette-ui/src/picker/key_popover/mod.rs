// SPDX-License-Identifier: GPL-2.0-or-later
//! The popover that edits one key (KeyPopover.tsx): the Key tab searches the
//! keycodes and wraps them (mod mask, mod-tap, LT, SH_T, LM), the Code tab
//! takes a hex value. It opens beside its key, and closes on Escape, on a
//! press outside it and when the window changes size.
//!
//! The owner keeps the `Entity<KeyPopover>` while it is open, draws it, and
//! writes what [`PopoverEvent`]s ask for. After a write it gives the new
//! keycode with [`KeyPopover::set_props`]. For another key it makes a new one.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::accesskit::Toggled;
use gpui_kit::base::{A11yDisabledExt as _, ElementExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    IntoElement, KeyDownEvent, Pixels, Render, Role, ScrollHandle, SharedString, Size, StyledText,
    Subscription, TestSupportExt as _, TextLayout, Window, div, point, px, size,
};

use super::bubbles::KeycodeBubble;
use super::popover_model::{PopoverModel, PopoverTab};
use super::popover_rules::{CodeField, Effect, MOD_NAMES, Mode, RIGHT_BIT};
use super::search::{SearchEntry, SearchScope, search, search_index};
use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, Icon, IconButton, Popover, PopoverSide, RemStyled as _, Side as TipSide, Tooltip,
};
use crate::i18n::{self, Args, Translate as _};
use crate::metrics::{
    Elevation, ICON_SM, LINE_SM, LINE_XS, RADIUS, RADIUS_MD, TEXT_SM, TEXT_XS, rem, space, to_pixels,
};
use crate::theme::{ActivePalette as _, color::with_alpha};

mod code_tab;
mod key_tab;
mod props;

pub use props::{KeyPopoverProps, PopoverEvent, RawAllowed};

const WIDTH: f32 = 320.;
const SIDEBAR_WIDTH: f32 = 56.;
/// The height with the layer sidebar.
const SIDEBAR_HEIGHT: f32 = 500.;
/// The gap to the key.
const GAP: f32 = 6.;
/// The room kept from the window's edges.
const EDGE: f32 = 4.;

/// What the popover's place depends on: its key, what it shows and its width.
type PlaceKey = (Bounds<Pixels>, PopoverTab, Mode, bool);

/// The index of the search and what it was built for.
struct Index {
    key: (bool, bool, String),
    entries: Rc<Vec<SearchEntry>>,
}

pub struct KeyPopover {
    id: ElementId,
    props: KeyPopoverProps,
    model: PopoverModel,
    search: Entity<InputState>,
    /// [`PopoverModel::search_id`] of the box in the last frame.
    search_seen: Option<u32>,
    /// The box's text as last given to or taken from the model, so that
    /// drawing never overwrites typing that has not been reported yet.
    box_text: SharedString,
    /// The box's placeholder, in the language of the last frame.
    placeholder: SharedString,
    hex: Entity<InputState>,
    /// What the hex input was last filled from, while the Code tab shows it.
    hex_for: Option<(i64, bool)>,
    index: Option<Index>,
    results_scroll: ScrollHandle,
    /// The layout of each listed result's description, by keycode name.
    details: HashMap<String, TextLayout>,
    bubble: Entity<KeycodeBubble>,
    focus: FocusHandle,
    /// Where the popover goes, worked out when it or its key changes.
    place: Option<(PlaceKey, gpui_kit::Point<Pixels>)>,
    size: Size<Pixels>,
    /// The window's size when the popover opened.
    viewport: Size<Pixels>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PopoverEvent> for KeyPopover {}

impl Focusable for KeyPopover {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl KeyPopover {
    pub fn new(
        id: impl Into<ElementId>,
        props: KeyPopoverProps,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = PopoverModel::new(&props.table, props.current, props.settings);
        let search = cx.new(|cx| InputState::new(window, cx));
        let hex = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&search, window, |this, input, event: &InputEvent, _, cx| {
                match event {
                    InputEvent::Change => {
                        let typed = input.read(cx).value();
                        this.box_text = typed.clone();
                        this.model.type_query(&typed);
                        cx.notify();
                    }
                    // Enter in the box applies a waiting pick, nothing else.
                    InputEvent::PressEnter { .. } if this.model.has_pending() => this.confirm(cx),
                    _ => {}
                }
            }),
            cx.subscribe_in(&hex, window, |this, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => cx.notify(),
                // A waiting pick goes first, as in the search box.
                InputEvent::PressEnter { .. } if this.model.has_pending() => this.confirm(cx),
                InputEvent::PressEnter { .. } => this.apply_code(cx),
                _ => {}
            }),
            // A moved window reports its bounds too.
            cx.observe_window_bounds(window, |this, window, cx| {
                if window.viewport_size() != this.viewport {
                    this.viewport = window.viewport_size();
                    cx.emit(PopoverEvent::Close);
                }
            }),
            // The focused control left the popover: the keys stay with it.
            cx.on_focus_lost(window, |this, window, cx| window.focus(&this.focus, cx)),
        ];
        Self {
            id: id.into(),
            props,
            model,
            search,
            search_seen: None,
            box_text: SharedString::default(),
            placeholder: SharedString::default(),
            hex,
            hex_for: None,
            index: None,
            results_scroll: ScrollHandle::new(),
            details: HashMap::new(),
            bubble: cx.new(|_| KeycodeBubble::new("popover-bubble")),
            focus: cx.focus_handle(),
            place: None,
            size: size(px(0.), px(0.)),
            viewport: window.viewport_size(),
            _subscriptions: subscriptions,
        }
    }

    pub fn props(&self) -> &KeyPopoverProps {
        &self.props
    }

    pub fn model(&self) -> &PopoverModel {
        &self.model
    }

    pub fn set_props(&mut self, props: KeyPopoverProps, cx: &mut Context<Self>) {
        let layer_changed = props.current_layer != self.props.current_layer;
        let table_changed = !Arc::ptr_eq(&props.table, &self.props.table);
        self.model.settings = props.settings;
        if layer_changed && props.current_layer.is_some() {
            self.model.show_layer(&props.table, props.current);
        } else {
            self.model.set_current(&props.table, props.current);
        }
        if table_changed || props.labels != self.props.labels {
            self.index = None;
        }
        self.props = props;
        cx.notify();
    }

    fn send(&mut self, effects: Vec<Effect>, cx: &mut Context<Self>) {
        for effect in effects {
            cx.emit(match effect {
                Effect::Select(keycode) => PopoverEvent::Select(keycode),
                Effect::Raw { code, advance } => PopoverEvent::Raw { code, advance },
                Effect::ModMask(mask) => PopoverEvent::ModMask(mask),
                Effect::Confirm => PopoverEvent::Confirm,
                Effect::ResetSearch => continue,
            });
        }
        cx.notify();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        let effects = self.model.confirm();
        self.send(effects, cx);
    }

    fn code_field(&self) -> CodeField {
        CodeField::new(&self.props.table, self.model.current(), self.props.settings.mask_only)
    }

    fn apply_code(&mut self, cx: &mut Context<Self>) {
        let typed = self.hex.read(cx).value();
        let allowed = self.props.raw_allowed.clone();
        let state = self.code_field().state(&self.props.table, &typed, allowed.as_deref());
        if let Some(code) = state.code.filter(|_| state.can_apply && !self.props.settings.writes_blocked) {
            cx.emit(PopoverEvent::Raw { code, advance: true });
        }
    }

    /// Brings the inputs in line with the state before drawing.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model.sync_search(&self.props.table);
        let search = self.model.search_id();
        if let Some(query) = self.model.query().map(|(query, _)| SharedString::from(query.to_owned())) {
            if self.box_text != query || self.search_seen != search {
                self.box_text = query.clone();
                self.search.update(cx, |input, cx| input.set_value(query, window, cx));
            }
            // A new box takes the focus.
            if self.search_seen != search {
                let focus = self.search.focus_handle(cx);
                window.defer(cx, move |window, cx| window.focus(&focus, cx));
            }
        }
        self.search_seen = search;
        // Away from the Code tab nothing is kept: what was typed and not
        // applied is gone.
        let field = (self.model.tab() == PopoverTab::Code)
            .then(|| (self.model.current(), self.props.settings.mask_only));
        if self.hex_for != field {
            self.hex_for = field;
            if field.is_some() {
                let text = self.code_field().initial();
                let digits = self.code_field().digits;
                self.hex.update(cx, |input, cx| {
                    input.set_validator(move |text, _| text.len() <= digits, cx);
                    input.set_value(text, window, cx);
                });
            }
        }
    }

    fn search_entries(&mut self, cx: &App) -> Rc<Vec<SearchEntry>> {
        let catalog = i18n::catalog(cx);
        let table = &self.props.table;
        let lm_mode = self.model.searches_lm_mods(table);
        let key = (lm_mode, self.model.basic_only(table), catalog.language().to_owned());
        if let Some(index) = &self.index
            && index.key == key
        {
            return index.entries.clone();
        }
        let scope =
            SearchScope { table, catalog, labels: self.props.labels.as_deref(), lm_mode, basic_only: key.1 };
        let entries = Rc::new(search_index(&scope));
        self.index = Some(Index { key, entries: entries.clone() });
        entries
    }

    /// The results for the box's text, as `(keycode name, detail)`.
    pub fn results(&mut self, cx: &App) -> Vec<String> {
        let Some(query) = self.model.query().filter(|(_, picked)| !picked).map(|(q, _)| q.to_owned()) else {
            return Vec::new();
        };
        let entries = self.search_entries(cx);
        search(&entries, &query).into_iter().map(|at| entries[at].keycode.qmk_id.to_string()).collect()
    }

    /// A listed result's description as drawn: a cut one ends in an ellipsis.
    pub fn drawn_detail(&self, qmk_id: &str) -> Option<String> {
        self.details.get(qmk_id).map(TextLayout::text)
    }

    // ---------- The parts ----------

    fn tab_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let tab = |this: &Self, which: PopoverTab, id: &'static str, key: &str, cx: &mut Context<Self>| {
            let active = this.model.tab() == which;
            let transparent = with_alpha(palette.accent, 0.);
            let content = palette.content;
            let label = cx.t(key);
            div()
                .id(id)
                .role(Role::Tab)
                .aria_label(label.clone())
                .aria_selected(active)
                .tab_index(0)
                .cursor_pointer()
                .whitespace_nowrap()
                .px(space(3.))
                .py(space(1.5))
                .border_bottom_rem(2.)
                .border_color(if active { palette.accent } else { transparent })
                .text_color(if active { palette.accent } else { palette.content_secondary })
                .when(active, |this| this.font_weight(FontWeight::SEMIBOLD))
                .when(!active, |this| this.hover(move |style| style.text_color(content)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let table = this.props.table.clone();
                    this.model.set_tab(&table, which);
                    cx.notify();
                }))
                .test_support()
                .child(label)
        };
        let close = cx.entity().downgrade();
        div()
            .flex()
            .px(space(2.))
            .pt(space(1.))
            .border_bottom_rem(1.)
            .border_color(palette.edge_subtle)
            .child(tab(self, PopoverTab::Key, "popover-tab-key", "editor.keymap.keyPopover.keyTab", cx))
            .child(tab(self, PopoverTab::Code, "popover-tab-code", "editor.keymap.keyPopover.codeTab", cx))
            .child(div().ml_auto().flex().items_center().child(
                IconButton::new("popover-close", IconName::X, cx.t("common.close")).on_click(
                    move |_, _, cx| {
                        close.update(cx, |_, cx| cx.emit(PopoverEvent::Close)).ok();
                    },
                ),
            ))
            .into_any_element()
    }

    /// Below the key, or above it without room below; centred on it and kept
    /// inside the window.
    fn position(&self, width: f32, window: &Window, cx: &App) -> gpui_kit::Point<Pixels> {
        let area = crate::shell::content_bounds(window, cx);
        let anchor = self.props.anchor;
        // With the border around the measured content.
        let (width, height) = (to_pixels(width, window), self.size.height + to_pixels(2., window));
        let (gap, edge) = (to_pixels(GAP, window), to_pixels(EDGE, window));
        let mut top = anchor.bottom() + gap;
        if top + height > area.bottom() && anchor.top() - gap - height > area.top() {
            top = anchor.top() - gap - height;
        }
        let top = top.min(area.bottom() - height - edge).max(area.top() + edge);
        let left = anchor.left() + anchor.size.width / 2. - width / 2.;
        let left = left.min(area.right() - width - edge).max(area.left() + edge);
        point(left, top)
    }
}

impl Render for KeyPopover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow(window, cx);
        let palette = cx.palette();
        let sidebar = self.props.sidebar();
        let width = if sidebar { WIDTH + SIDEBAR_WIDTH } else { WIDTH };
        let tab = self.model.tab();
        let mode = self.model.mode();
        let key_tab = tab == PopoverTab::Key;

        let key = (self.props.anchor, tab, mode, sidebar);
        let measured = self.size.height > px(0.);
        let origin = match self.place {
            Some((placed, origin)) if placed == key => origin,
            _ => {
                let origin = self.position(width, window, cx);
                if measured {
                    self.place = Some((key, origin));
                }
                origin
            }
        };

        let modes = (key_tab && self.model.mode_buttons()).then(|| self.mode_row(cx));
        let layers = (key_tab && mode.has_layer()).then(|| self.layer_row(cx));
        let modifiers = (key_tab && mode.has_modifiers()).then(|| self.modifier_rows(cx));
        let (search_box, results) = if self.model.shows_search() {
            let results = self.results_list(cx);
            (Some(self.search_box(window, cx)), Some(results))
        } else {
            (None, None)
        };
        let code = (tab == PopoverTab::Code).then(|| self.code_tab(cx));
        let history = self.history(cx);
        let sidebar_element = sidebar.then(|| self.sidebar(cx));
        let area = crate::shell::content_bounds(window, cx);
        let this = cx.entity().downgrade();

        let content = div()
            .id("key-popover-content")
            .track_focus(&self.focus)
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .w_full()
            .when(sidebar, |this| this.h(rem(SIDEBAR_HEIGHT - 2.)).pl(rem(SIDEBAR_WIDTH)))
            .max_h(area.size.height - to_pixels(2. * 8., window))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .capture_key_down(cx.listener(Self::key_down))
            .children(sidebar_element)
            .child(self.tab_row(cx))
            .children(modes)
            .children(layers)
            .children(modifiers)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(space(2.))
                    .px(space(3.))
                    .py(space(2.))
                    .children(search_box)
                    .children(results.map(|results| {
                        let bubble = self.bubble.clone();
                        div()
                            .id("popover-results")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.results_scroll)
                            .on_scroll(move |_, _, cx| bubble.update(cx, KeycodeBubble::hide))
                            .children(results)
                    }))
                    .children(code),
            )
            .children(history)
            .on_prepaint(move |bounds, _, cx| {
                let this = this.clone();
                cx.defer(move |cx| {
                    this.update(cx, |popover, cx| {
                        if popover.size != bounds.size {
                            popover.size = bounds.size;
                            cx.notify();
                        }
                    })
                    .ok();
                });
            });

        let close = cx.entity().downgrade();
        let anchor = Bounds::new(origin, size(px(0.), px(0.)));
        div()
            .child(
                Popover::new(self.id.clone(), cx.t("editor.keymap.keyPopover.keyTab"), anchor)
                    .side(PopoverSide::Below)
                    .offset(0.)
                    .on_close(move |_, cx| {
                        close.update(cx, |_, cx| cx.emit(PopoverEvent::Close)).ok();
                    })
                    .w(rem(width))
                    .bg(palette.surface_alt)
                    .shadow(Elevation::Modal.shadows(window))
                    // Placed once its size is known.
                    .opacity(if measured { 1. } else { 0. })
                    .child(content),
            )
            .child(self.bubble.clone())
    }
}

impl KeyPopover {
    /// Enter applies a waiting pick, wherever the focus is in the popover.
    /// Without one it presses the focused control, or is done when none has
    /// the focus.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let typing = window.context_stack().iter().any(|context| context.contains("Input"));
        if event.keystroke.key != "enter" || typing {
            return;
        }
        if !self.model.has_pending() && !self.focus.is_focused(window) {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        self.confirm(cx);
    }
}
