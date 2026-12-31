// SPDX-License-Identifier: GPL-2.0-or-later
//! A chart element: the drawn plot, its pointer handling and the legend.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{
    App, Entity, HitboxBehavior, InteractiveElement as _, IntoElement, MouseMoveEvent, ParentElement as _,
    ScrollEvent, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    canvas, div, prelude::*,
};
use pipette_analyze::color::CHART_LEGEND_FONT_SIZE;

use super::data::ChartData;
use super::paint::{Frame, hover_marks, paint};
use super::resolve;
use super::tip::{ChartTip, Hover};
use crate::components::Tooltip;
use crate::metrics::{REM_PX, rem, space};
use crate::theme::ActivePalette as _;

/// Asked for by a click on a series of the legend, with the series' key.
pub type LegendToggle = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

fn legend(id: &SharedString, data: &ChartData, toggle: Option<LegendToggle>, cx: &App) -> gpui_kit::Div {
    let palette = cx.palette();
    // By name, not in the order the series are drawn in.
    let mut named: Vec<_> = data.series.iter().collect();
    named.sort_by(|a, b| a.name.cmp(&b.name));
    let items = named.into_iter().map(|series| {
        let color = resolve(series.color, cx);
        let text = if series.hidden { palette.content_muted } else { palette.content };
        let item_id = SharedString::from(format!("{id}-legend-{}", series.key));
        let key = series.key.clone();
        let item = div()
            .id(item_id.clone())
            .test_support()
            .flex()
            .items_center()
            .gap(space(1.))
            .text_color(text)
            .aria_selected(!series.hidden)
            .aria_label(series.name.clone())
            .child(div().size(rem(8.)).rounded_full().bg(color))
            .child(series.name.clone())
            .when_some(toggle.clone(), |this, toggle| {
                this.cursor_pointer().on_click(move |_, window, cx| toggle(&key, window, cx))
            });
        match &series.description {
            Some(description) => Tooltip::new(
                SharedString::from(format!("{item_id}-tooltip")),
                description.clone(),
                item.into_any_element(),
            )
            .into_any_element(),
            None => item.into_any_element(),
        }
    });
    div()
        .flex()
        .flex_shrink_0()
        .justify_center()
        .gap(space(3.))
        .pt(space(1.))
        .text_size(rem(CHART_LEGEND_FONT_SIZE))
        .children(items)
}

/// The chart `data`, as large as its parent gives it. `id` names it; its
/// tooltip goes to `tip`.
pub fn chart(
    id: SharedString,
    data: &Arc<ChartData>,
    tip: &Entity<ChartTip>,
    toggle: Option<LegendToggle>,
    cx: &App,
) -> impl IntoElement + use<> {
    let legend = data.legend.then(|| legend(&id, data, toggle, cx));
    let (drawn, tip, owner) = (Arc::clone(data), tip.clone(), id.clone());
    let plot = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let zoom = window.rem_size().as_f32() / REM_PX;
            let frame = Frame { origin: bounds.origin, zoom };
            let size = (bounds.size.width.as_f32() / zoom, bounds.size.height.as_f32() / zoom);
            paint(&drawn, size, frame, window, cx);

            let (data, tip_on_move, owner_on_move) = (Arc::clone(&drawn), tip.clone(), owner.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                let plot = data.plot(size.0, size.1);
                let (x, y) = frame.design(event.position);
                let row = hitbox.is_hovered(window).then(|| data.row_at(&plot, x, y)).flatten();
                let Some(row) = row else {
                    if tip_on_move.read(cx).is_owned_by(&owner_on_move) {
                        tip_on_move.update(cx, ChartTip::clear);
                    }
                    return;
                };
                if tip_on_move.read(cx).is_at(&owner_on_move, row) {
                    return;
                }
                let (dots, cursor) = hover_marks(&data, &plot, row, frame, cx);
                let hover = Hover {
                    owner: owner_on_move.clone(),
                    row,
                    at: event.position,
                    tooltip: (data.tooltip)(row),
                    dots,
                    cursor: Some(cursor),
                };
                tip_on_move.update(cx, |tip, cx| tip.show(hover, cx));
            });
            // Scrolled content moves from under the bubble.
            let tip = tip.clone();
            window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                if phase.bubble() {
                    tip.update(cx, ChartTip::clear);
                }
            });
        },
    )
    .size_full();
    let plot_id = SharedString::from(format!("{id}-plot"));
    div()
        .id(id)
        .test_support()
        .flex()
        .flex_col()
        .size_full()
        .child(div().id(plot_id).test_support().flex_1().min_h_0().child(plot))
        .children(legend)
}
