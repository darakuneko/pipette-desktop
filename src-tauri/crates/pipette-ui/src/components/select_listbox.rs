// SPDX-License-Identifier: GPL-2.0-or-later
//! The open list of a [`super::Select`]. Only the rows in view are built.

use std::ops::Range;

use gpui_kit::base::ElementExt as _;
use gpui_kit::{
    AnyElement, App, Bounds, ElementId, Entity, EntityId, FontWeight, InteractiveElement as _, IntoElement,
    ListSizingBehavior, MouseButton, ParentElement as _, Pixels, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, point, prelude::*,
    uniform_list,
};

use super::floating::Floating;
use super::scroll::with_scrollbar;
use super::select::{ChangeHandler, ListSide, State, pick};
use super::surface::surface_text;
use super::{RemStyled as _, SelectOption, SelectOptions, child_id, layers};
use crate::metrics::{
    Elevation, LINE_SM, LINE_XS, RADIUS, TEXT_SM, TEXT_XS, VIEWPORT_MARGIN_PX, rem, space, to_pixels,
};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The most a footer's list is high (`max-h-60`).
const FOOTER_MAX_HEIGHT: f32 = 240.;
/// Between the trigger and the list.
const GAP: f32 = 4.;

pub(crate) struct List {
    pub(crate) id: ElementId,
    pub(crate) label: SharedString,
    pub(crate) options: SelectOptions,
    pub(crate) value: SharedString,
    pub(crate) footer: bool,
    pub(crate) side: ListSide,
    pub(crate) layer: EntityId,
    pub(crate) state: Entity<State>,
    pub(crate) on_change: Option<ChangeHandler>,
}

/// Whether the list goes above the trigger, and the height it has there.
fn room(side: ListSide, trigger: Bounds<Pixels>, window: &Window, cx: &App) -> (bool, Pixels) {
    let viewport = crate::shell::content_bounds(window, cx);
    let spare = to_pixels(GAP + VIEWPORT_MARGIN_PX, window);
    let above = trigger.top() - viewport.top() - spare;
    let below = viewport.bottom() - trigger.bottom() - spare;
    match side {
        ListSide::Above => (true, above),
        ListSide::Below => (false, below),
        ListSide::Auto if below >= above => (false, below),
        ListSide::Auto => (true, above),
    }
}

pub(crate) fn attach(floating: Floating, list: List, priority: usize) -> Floating {
    let (side, footer) = (list.side, list.footer);
    floating.surface(
        priority,
        move |trigger, window, cx| render(list, trigger, window, cx),
        move |trigger, size, window, cx| {
            let viewport = crate::shell::content_bounds(window, cx);
            let gap = to_pixels(GAP, window);
            let top = if room(side, trigger, window, cx).0 {
                trigger.top() - gap - size.height
            } else {
                trigger.bottom() + gap
            };
            // Right edges aligned for the footer's, left ones for a form's.
            let left = if footer {
                trigger.right() - size.width
            } else {
                trigger.left().min(viewport.right() - size.width - to_pixels(VIEWPORT_MARGIN_PX, window))
            };
            point(left.max(viewport.left()), top.max(viewport.top()))
        },
    )
}

fn render(list: List, trigger: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
    let palette = cx.palette();
    let footer = list.footer;
    let scroll = list.state.read(cx).scroll.clone();
    let has_tags = list.options.iter().any(|option| option.tag.is_some());
    let size = to_pixels(if footer { 12. } else { 14. }, window);
    let widest = list.options.widths(size, window, cx).row;
    let (_, mut height) = room(list.side, trigger, window, cx);
    if footer {
        height = height.min(to_pixels(FOOTER_MAX_HEIGHT, window));
    }
    let height = height.max(Pixels::ZERO);
    let id = list.id.clone();
    let layer = list.layer;
    let outside = list.state.clone();
    let shadow = Elevation::Dropdown.shadows(window);

    let rows = uniform_list(child_id(&id, "rows"), list.options.len(), {
        let options = list.options.clone();
        let (value, state, on_change) = (list.value, list.state, list.on_change);
        let id = list.id;
        move |range: Range<usize>, _: &mut Window, cx: &mut App| {
            let active = state.read(cx).active.min(options.len().saturating_sub(1));
            range
                .filter_map(|index| {
                    let row = Row {
                        id: child_id(&id, format!("option-{index}")),
                        index,
                        option: options.get(index)?.clone(),
                        selected: options.get(index)?.id == value,
                        highlighted: index == active,
                        state: state.clone(),
                        on_change: on_change.clone(),
                    };
                    Some(row.render(cx))
                })
                .collect::<Vec<_>>()
        }
    })
    .with_width_from_item(Some(widest))
    .with_sizing_behavior(ListSizingBehavior::Infer)
    .flex_auto()
    .min_h_0()
    .track_scroll(&scroll);

    let (text, line) = if footer { (TEXT_XS, LINE_XS) } else { (TEXT_SM, LINE_SM) };
    surface_text(div(), text, line, window, cx)
        .id(child_id(&id, "listbox"))
        .test_support()
        .role(Role::ListBox)
        .aria_label(list.label)
        .occlude()
        .flex()
        .flex_col()
        .min_w(trigger.size.width)
        .max_h(height)
        .when(has_tags, |this| this.max_w(space(64.)))
        .py(rem(2.))
        .rounded(RADIUS)
        .border_rem(1.)
        .border_color(palette.edge)
        .bg(palette.surface)
        .shadow(shadow)
        .text_color(palette.content)
        // Presses on the list itself (its padding, the scrollbar) leave the
        // focus where it is.
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        // A form's list is a native `<select>`: a press elsewhere closes it and
        // goes no further, so that one press does not also close the modal
        // around it. The footer's is the app's own, whose press goes on to what
        // is under it.
        .on_mouse_down_out(move |event, window, cx| {
            // A press on the trigger is the trigger's to handle.
            if trigger.contains(&event.position) || layers::covered_at(layer, event.position, window, cx) {
                return;
            }
            if !footer {
                window.prevent_default();
                cx.stop_propagation();
            }
            outside.update(cx, State::close);
        })
        .child(with_scrollbar(child_id(&id, "scrollbar"), &scroll, rows))
        .on_prepaint(move |bounds, window, cx| layers::set_bounds(layer, bounds, window, cx))
        .into_any_element()
}

struct Row {
    id: ElementId,
    index: usize,
    option: SelectOption,
    selected: bool,
    highlighted: bool,
    state: Entity<State>,
    on_change: Option<ChangeHandler>,
}

impl Row {
    fn render(self, cx: &App) -> AnyElement {
        let palette = cx.palette();
        let (text, background) = match (self.selected, self.highlighted) {
            (true, true) => (palette.accent, Some(with_alpha(palette.accent, 0.2))),
            (true, false) => (palette.accent, Some(with_alpha(palette.accent, 0.1))),
            (false, true) => (palette.content, Some(palette.surface_hover)),
            (false, false) => (palette.content, None),
        };
        let Self { id, index, option, selected, state, on_change, .. } = self;
        let hover = state.clone();
        let name = option.name.clone();
        let tag = option.tag.clone();
        div()
            .id(id)
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_selected(selected)
            .flex()
            .w_full()
            .items_center()
            .gap(space(2.))
            .px(space(2.5))
            .py(space(1.))
            .cursor_pointer()
            .text_color(text)
            .when_some(background, |this, background| this.bg(background))
            .on_hover(move |hovered, _, cx| {
                if *hovered {
                    hover.update(cx, |state, cx| {
                        state.active = index;
                        cx.notify();
                    });
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // The trigger keeps the focus through a pick.
                window.prevent_default();
                cx.stop_propagation();
                pick(&state, Some(&option), on_change.as_ref(), window, cx);
            })
            .child(div().flex_1().min_w_0().truncate().child(name))
            .when_some(tag, |this, tag| {
                let (color, weight) = if tag.accent {
                    (palette.accent, FontWeight::MEDIUM)
                } else {
                    (palette.content_secondary, FontWeight::NORMAL)
                };
                this.child(
                    div()
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .text_color(color)
                        .font_weight(weight)
                        .child(tag.label),
                )
            })
            .into_any_element()
    }
}
