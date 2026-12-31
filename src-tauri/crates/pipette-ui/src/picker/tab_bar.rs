// SPDX-License-Identifier: GPL-2.0-or-later
//! The picker's tab bar (KeycodeTabBar.tsx) and its reorder mode
//! (use-keycode-tab-reorder.ts): a long press on a tab, Shift+F10 or the menu
//! key opens it; tabs are dragged or moved with the arrows; Enter, Escape,
//! Done or a press outside the bar close it.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, ElementId, FocusHandle, FontWeight, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, Render, Role, SharedString, Task, TestSupportExt as _,
    Window, div, px,
};

use super::content::visible_tabs;
use super::tab_order::{KEYBOARD_TAB, move_visible, resolve_full_order};
use super::view::{Picker, PickerEvent, PickerProps};
use crate::assets::IconName;
use crate::components::{IconButton, RemStyled as _, Tooltip, focus_ring, modal_count};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_XS, RADIUS, RADIUS_LG, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

const LONG_PRESS: Duration = Duration::from_millis(500);
/// A press that moves further is a scroll or drag, not a long press.
const MOVE_TOLERANCE: Pixels = px(8.);

struct Press {
    at: Point<Pixels>,
    _timer: Task<()>,
}

/// The state of the reorder mode.
#[derive(Default)]
pub(super) struct Reorder {
    pub(super) active: bool,
    /// The dialogs open when the mode was first drawn: a further one covers
    /// the bar.
    modals: Option<usize>,
    press: Option<Press>,
    /// Focus handles of the tabs, to keep the focus on a moved tab.
    focus: Vec<(String, FocusHandle)>,
    /// The last move or reset, for screen readers.
    announcement: SharedString,
    /// The tab last pressed or moved, which keeps the focus on leaving.
    last: Option<String>,
}

/// The dragged tab.
struct Dragged {
    id: String,
    label: SharedString,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        div()
            .px(space(3.))
            .py(space(1.5))
            .rounded(RADIUS)
            .border_rem(1.)
            .border_color(palette.accent)
            .bg(palette.surface_alt)
            .opacity(0.8)
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content)
            .child(self.label.clone())
    }
}

/// The i18n key of a tab's label.
fn label_key(props: &PickerProps, id: &str) -> &'static str {
    if id == KEYBOARD_TAB {
        return "editor.keymap.keyboardTab";
    }
    let options = super::content::ContentOptions {
        table: &props.table,
        mask_only: props.mask_only,
        lm_mode: props.lm_mode,
        split: props.split,
        view: props.view,
        labels: None,
    };
    visible_tabs(&options).into_iter().find(|tab| tab.id == id).map_or("", |tab| tab.label_key)
}

impl Picker {
    fn tab_focus(&mut self, id: &str, cx: &mut Context<Self>) -> FocusHandle {
        if let Some((_, focus)) = self.reorder.focus.iter().find(|(have, _)| have == id) {
            return focus.clone();
        }
        let focus = cx.focus_handle();
        self.reorder.focus.push((id.to_owned(), focus.clone()));
        focus
    }

    /// Whether the reorder mode is open.
    pub fn reordering(&self) -> bool {
        self.reorder.active
    }

    fn enter_reorder(&mut self, cx: &mut Context<Self>) {
        self.reorder.press = None;
        if !std::mem::replace(&mut self.reorder.active, true) {
            self.reorder.modals = None;
            cx.emit(PickerEvent::ReorderModeChanged(true));
        }
        self.reorder.announcement = cx.t("editor.keymap.tabReorder.hint");
        cx.notify();
    }

    pub(super) fn leave_reorder(&mut self, cx: &mut Context<Self>) {
        self.reorder.press = None;
        if std::mem::take(&mut self.reorder.active) {
            self.reorder.announcement = SharedString::default();
            cx.emit(PickerEvent::ReorderModeChanged(false));
            cx.notify();
        }
    }

    /// Leaves the mode with the focus kept in the bar.
    fn finish_reorder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_reorder(cx);
        let tab = self.reorder.last.clone().unwrap_or_else(|| self.tab().to_string());
        let focus = self.tab_focus(&tab, cx);
        window.focus(&focus, cx);
    }

    /// Selects a tab the user works with, unless it is the shown one.
    fn take_tab(&mut self, id: &str, cx: &mut Context<Self>) {
        self.reorder.last = Some(id.to_owned());
        if self.tab().as_ref() != id {
            self.select_tab(id.to_owned(), cx);
        }
    }

    fn set_tab_order(&mut self, order: Option<Vec<String>>, cx: &mut Context<Self>) {
        let mut props = (*self.props).clone();
        props.tab_order = order.clone().map(Arc::new);
        self.set_props(props, cx);
        cx.emit(PickerEvent::TabOrderChanged(order));
    }

    fn move_tab(&mut self, from: &str, to: usize, cx: &mut Context<Self>) -> bool {
        let full = resolve_full_order(self.props.tab_order.as_deref().map(Vec::as_slice));
        let shown = self.tabs();
        let next = move_visible(&full, &shown, from, to);
        if next == full {
            return false;
        }
        let name = cx.t(label_key(&self.props, from));
        let args = Args::new()
            .with("name", name.to_string())
            .with("position", (to + 1) as f64)
            .with("total", shown.len() as f64);
        self.reorder.announcement = cx.t_args("editor.keymap.tabReorder.moved", &args);
        self.set_tab_order(Some(next), cx);
        true
    }

    fn reset_order(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.props.tab_order.is_none() {
            return;
        }
        self.set_tab_order(None, cx);
        self.reorder.announcement = cx.t("editor.keymap.tabReorder.resetDone");
        let tab = self.reorder.last.clone().unwrap_or_else(|| self.tab().to_string());
        let focus = self.tab_focus(&tab, cx);
        window.focus(&focus, cx);
    }

    /// Enter and Escape end the mode, except Enter on a button of the hint
    /// row, which presses it.
    pub(super) fn reorder_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.reorder.active || !matches!(key, "enter" | "escape") {
            return false;
        }
        let on_tab = self.reorder.focus.iter().any(|(_, focus)| focus.is_focused(window));
        let elsewhere = window
            .focused(cx)
            .is_some_and(|focused| focused != self.focus && self.focus.contains(&focused, window));
        if key == "enter" && elsewhere && !on_tab {
            return false;
        }
        if cx.has_active_drag() {
            cx.stop_active_drag(window);
            return true;
        }
        self.finish_reorder(window, cx);
        true
    }

    fn tab_key(&mut self, id: &str, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.props.reorderable {
            return;
        }
        let key = event.keystroke.key.as_str();
        if !self.reorder.active {
            let menu = key == "menu" || (key == "f10" && event.keystroke.modifiers.shift);
            if menu {
                cx.stop_propagation();
                self.take_tab(id, cx);
                self.enter_reorder(cx);
            }
            return;
        }
        if !matches!(key, "left" | "right") {
            return;
        }
        cx.stop_propagation();
        window.prevent_default();
        let shown = self.tabs();
        let Some(at) = shown.iter().position(|have| have == id) else { return };
        let to = if key == "left" { at.checked_sub(1) } else { Some(at + 1) };
        let Some(to) = to else { return };
        if !self.move_tab(id, to, cx) {
            return;
        }
        self.take_tab(id, cx);
        let focus = self.tab_focus(id, cx);
        window.focus(&focus, cx);
    }

    fn press_tab(&mut self, id: &str, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if !self.props.reorderable {
            return;
        }
        if self.reorder.active {
            self.take_tab(id, cx);
            return;
        }
        let tab = id.to_owned();
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LONG_PRESS).await;
            this.update(cx, |this, cx| {
                this.reorder.press = None;
                this.take_tab(&tab, cx);
                this.enter_reorder(cx);
            })
            .ok();
        });
        self.reorder.press = Some(Press { at: event.position, _timer: timer });
    }

    fn tab_button(&mut self, id: &str, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let focus = self.tab_focus(id, cx);
        let active = self.tab().as_ref() == id;
        let reordering = self.reorder.active;
        let label = cx.t(label_key(&self.props, id));
        let tab: String = id.to_owned();
        let element_id = ElementId::Name(format!("picker-tab-{id}").into());
        let transparent = with_alpha(palette.accent, 0.);
        let (indicator, text, weight) = if active {
            (palette.accent, palette.accent, FontWeight::SEMIBOLD)
        } else {
            (transparent, palette.content_secondary, FontWeight::NORMAL)
        };
        let (click, press, key, drop) = (tab.clone(), tab.clone(), tab.clone(), tab.clone());
        let hover_color = palette.content;
        let shift_hint = (self.props.reorderable && !reordering).then_some("Shift+F10");
        let mut button = div()
            .id(element_id)
            .role(Role::Tab)
            .aria_label(label.clone())
            .aria_selected(active)
            .track_focus(&focus.clone().tab_stop(true).tab_index(0))
            .relative()
            .flex_none()
            .cursor_pointer()
            .whitespace_nowrap()
            .px(space(3.))
            .py(space(1.5))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(text)
            .font_weight(weight)
            .border_bottom_rem(2.)
            .border_color(indicator)
            .when_some(shift_hint, |this, keys| this.aria_keyshortcuts(keys))
            .when(!active, |this| this.hover(move |style| style.text_color(hover_color)))
            .child(label.clone())
            .children(focus_ring(&focus, 0., window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                // The release does not reach a listener after this one.
                this.reorder.press = None;
                if this.reorder.active {
                    this.take_tab(&click, cx);
                } else {
                    this.reorder.last = Some(click.clone());
                    this.select_tab(click.clone(), cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| this.press_tab(&press, event, cx)),
            )
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.reorder.press = None))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, _| {
                let moved = this.reorder.press.as_ref().is_some_and(|press| {
                    let (dx, dy) = (event.position.x - press.at.x, event.position.y - press.at.y);
                    (dx.as_f32().powi(2) + dy.as_f32().powi(2)).sqrt() > MOVE_TOLERANCE.as_f32()
                });
                if moved {
                    this.reorder.press = None;
                }
            }))
            .on_hover(cx.listener(|this, hovered: &bool, _, _| {
                if !*hovered {
                    this.reorder.press = None;
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                this.tab_key(&key, event, window, cx);
            }));
        if reordering {
            let dragged_label = label.clone();
            button = button
                .cursor_grab()
                .child(
                    // An outline takes no room, so the tabs do not move.
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .left_0()
                        .border_rem(1.)
                        .border_dashed()
                        .border_color(palette.edge),
                )
                .on_drag(Dragged { id: tab.clone(), label: dragged_label }, |dragged, _, _, cx| {
                    let (id, label) = (dragged.id.clone(), dragged.label.clone());
                    cx.new(|_| Dragged { id, label })
                })
                .drag_over::<Dragged>(move |style, _, _, _| style.bg(with_alpha(palette.accent, 0.1)))
                .on_drop(cx.listener(move |this, dragged: &Dragged, _, cx| {
                    let Some(to) = this.tabs().iter().position(|have| *have == drop) else { return };
                    let from = dragged.id.clone();
                    this.move_tab(&from, to, cx);
                }));
        }
        button.test_support().into_any_element()
    }

    pub(super) fn tab_bar(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let ids = self.tabs();
        let tabs: Vec<AnyElement> = ids.iter().map(|id| self.tab_button(id, window, cx)).collect();
        let close = self.props.closable.then(|| {
            let this = cx.entity().downgrade();
            div().ml_auto().flex().flex_shrink_0().items_center().py(space(1.5)).child(
                IconButton::new("tabbed-keycodes-close", IconName::X, cx.t("common.close")).on_click(
                    move |_, _, cx| {
                        cx.stop_propagation();
                        this.update(cx, |_, cx| cx.emit(PickerEvent::Close)).ok();
                    },
                ),
            )
        });
        let row = div()
            .flex()
            .px(space(3.))
            .pt(space(1.))
            .border_bottom_rem(1.)
            .border_color(palette.edge_subtle)
            .child(
                div()
                    .id("picker-tabs")
                    .test_support()
                    .role(Role::TabList)
                    .flex()
                    .min_w_0()
                    .gap(space(0.5))
                    .overflow_x_scroll()
                    .children(tabs),
            )
            .children(close);
        let hint = self.reorder.active.then(|| {
            let this = cx.entity().downgrade();
            let done = this.clone();
            let can_reset = self.props.tab_order.is_some();
            // `IMPORT_BTN` at the width both labels fit.
            let mode_button = move |id: &'static str, label: SharedString, disabled: bool| {
                let (hover_text, hover_border) = (palette.content, palette.content_muted);
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .flex()
                    .justify_center()
                    .min_w(rem(64.))
                    .rounded(RADIUS_LG)
                    .border_rem(1.)
                    .border_color(palette.edge)
                    .bg(with_alpha(palette.surface, 0.3))
                    .px(space(3.))
                    .py(space(1.5))
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.content_muted)
                    .when(disabled, |this| this.opacity(0.5))
                    .when(!disabled, |this| {
                        this.tab_index(0)
                            .cursor_pointer()
                            .focus(|style| style.border_color(palette.accent))
                            .hover(move |style| style.text_color(hover_text).border_color(hover_border))
                    })
                    .child(label)
            };
            let reset = mode_button("keycode-tab-reorder-reset", cx.t("common.reset"), !can_reset)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    this.update(cx, |this, cx| this.reset_order(window, cx)).ok();
                })
                .test_support();
            let finish = mode_button("keycode-tab-reorder-done", cx.t("common.done"), false)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    done.update(cx, |this, cx| this.finish_reorder(window, cx)).ok();
                })
                .test_support();
            div()
                .flex()
                .items_center()
                .gap(space(2.))
                .px(space(3.))
                .py(space(1.))
                .border_bottom_rem(1.)
                .border_color(palette.edge_subtle)
                .child(
                    div()
                        .min_w_0()
                        .text_size(TEXT_XS)
                        .line_height(LINE_XS)
                        .text_color(palette.content_muted)
                        .child(cx.t("editor.keymap.tabReorder.hint")),
                )
                .child(div().ml_auto().child(Tooltip::new(
                    "keycode-tab-reorder-reset-tip",
                    cx.t("editor.keymap.tabReorder.resetLabel"),
                    reset.into_any_element(),
                )))
                .child(finish)
        });
        let announcement = (!self.reorder.announcement.is_empty()).then(|| {
            div()
                .id("picker-tab-announcement")
                .test_support()
                .role(Role::Status)
                .aria_label(self.reorder.announcement.clone())
                .absolute()
                .size_0()
        });
        let reordering = self.reorder.active;
        div()
            .id("picker-tab-bar")
            .flex_shrink_0()
            .on_click(|_, _, _| {})
            .when(reordering, |this| {
                this.on_mouse_down_out(cx.listener(|this, _, _, cx| this.leave_reorder(cx)))
            })
            .child(row)
            .children(hint)
            .children(announcement)
            .into_any_element()
    }
}

/// Focus moving to another control ends the mode, as a press outside does,
/// and so does a dialog opening over the bar.
pub(super) fn end_when_left(picker: &mut Picker, window: &Window, cx: &mut Context<Picker>) {
    if !picker.reorder.active {
        return;
    }
    let inside = window.focused(cx).is_none_or(|focused| picker.focus.contains(&focused, window));
    let modals = modal_count(window, cx);
    let covered = modals > *picker.reorder.modals.get_or_insert(modals);
    if !inside || covered {
        picker.leave_reorder(cx);
    }
}
