// SPDX-License-Identifier: GPL-2.0-or-later
//! A pie with its legend: slices go counter-clockwise from three o'clock.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use gpui_kit::{
    App, Entity, HitboxBehavior, InteractiveElement as _, IntoElement, MouseMoveEvent, ParentElement as _,
    PathBuilder, Pixels, Point, SharedString, Styled as _, TestSupportExt as _, Window, canvas, div, point,
    px,
};
use pipette_analyze::chart::Tooltip;
use pipette_analyze::color::Color;

use super::resolve;
use super::tip::{ChartTip, Hover};
use crate::metrics::{REM_PX, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// The pie's radius as a share of half the room.
const RADIUS: f32 = 0.8;
/// The most radians of one straight piece of an arc.
const STEP: f32 = PI / 90.;

pub struct PieSlice {
    pub name: SharedString,
    pub value: f64,
    pub color: Color,
    pub tooltip: Tooltip,
}

pub struct PieData {
    pub slices: Vec<PieSlice>,
}

impl PieData {
    /// The start and end angle of each slice.
    pub fn angles(&self) -> Vec<(f32, f32)> {
        let total: f64 = self.slices.iter().map(|s| s.value).sum();
        let mut at = 0.;
        self.slices
            .iter()
            .map(|slice| {
                let from = at;
                if total > 0. {
                    at += (slice.value / total) as f32 * TAU;
                }
                (from, at)
            })
            .collect()
    }

    /// The slice at `x`, `y` of a pie drawn in `width` by `height`.
    pub fn slice_at(&self, (width, height): (f32, f32), x: f32, y: f32) -> Option<usize> {
        let radius = width.min(height) / 2. * RADIUS;
        let (dx, dy) = (x - width / 2., height / 2. - y);
        if dx.hypot(dy) > radius {
            return None;
        }
        let angle = dy.atan2(dx).rem_euclid(TAU);
        self.angles().iter().position(|&(from, to)| angle >= from && angle < to)
    }
}

fn paint(data: &PieData, center: Point<Pixels>, radius: Pixels, line: Pixels, window: &mut Window, cx: &App) {
    let surface = cx.palette().surface;
    let on_arc = |angle: f32| center + point(radius * angle.cos(), -radius * angle.sin());
    for (slice, (from, to)) in data.slices.iter().zip(data.angles()) {
        if to <= from {
            continue;
        }
        let steps = ((to - from) / STEP).ceil().max(1.) as usize;
        let outline = |mut path: PathBuilder| {
            path.move_to(center);
            for step in 0..=steps {
                path.line_to(on_arc(from + (to - from) * step as f32 / steps as f32));
            }
            path.close();
            path
        };
        if let Ok(path) = outline(PathBuilder::fill()).build() {
            window.paint_path(path, resolve(slice.color, cx));
        }
        if let Ok(path) = outline(PathBuilder::stroke(line)).build() {
            window.paint_path(path, surface);
        }
    }
}

/// The pie `data` in an area `height` design pixels high, its legend
/// included. `id` names it; its tooltip goes to `tip`.
pub fn pie(
    id: SharedString,
    data: &Arc<PieData>,
    height: f32,
    tip: &Entity<ChartTip>,
    cx: &App,
) -> impl IntoElement + use<> {
    let (drawn, tip, owner) = (Arc::clone(data), tip.clone(), id.clone());
    let area = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let zoom = window.rem_size().as_f32() / REM_PX;
            let size = (bounds.size.width.as_f32() / zoom, bounds.size.height.as_f32() / zoom);
            let radius = px(size.0.min(size.1) / 2. * RADIUS * zoom);
            paint(&drawn, bounds.center(), radius, px(zoom), window, cx);
            let (data, tip, owner) = (Arc::clone(&drawn), tip.clone(), owner.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                let at = event.position - bounds.origin;
                let slice = hitbox
                    .is_hovered(window)
                    .then(|| data.slice_at(size, at.x.as_f32() / zoom, at.y.as_f32() / zoom))
                    .flatten();
                let Some(slice) = slice else {
                    if tip.read(cx).is_owned_by(&owner) {
                        tip.update(cx, ChartTip::clear);
                    }
                    return;
                };
                if !tip.read(cx).is_at(&owner, slice) {
                    let tooltip = data.slices.get(slice).map(|s| s.tooltip.clone()).unwrap_or_default();
                    let hover = Hover {
                        owner: owner.clone(),
                        row: slice,
                        at: event.position,
                        tooltip,
                        dots: Vec::new(),
                        cursor: None,
                    };
                    tip.update(cx, |tip, cx| tip.show(hover, cx));
                }
            });
        },
    )
    .size_full();
    // By name, not in the order of the slices.
    let mut named: Vec<_> = data.slices.iter().collect();
    named.sort_by(|a, b| a.name.cmp(&b.name));
    let legend =
        div().flex().flex_shrink_0().flex_wrap().justify_center().gap(space(3.)).text_size(TEXT_XS).children(
            named.into_iter().map(|slice| {
                let color = resolve(slice.color, cx);
                div()
                    .flex()
                    .items_center()
                    .gap(space(1.))
                    .text_color(color)
                    .child(div().size(rem(10.)).bg(color))
                    .child(slice.name.clone())
            }),
        );
    let plot_id = SharedString::from(format!("{id}-plot"));
    div()
        .id(id)
        .test_support()
        .flex()
        .flex_col()
        .w_full()
        .h(rem(height))
        .flex_shrink_0()
        .child(div().id(plot_id).test_support().flex_1().min_h_0().child(area))
        .child(legend)
}

#[cfg(test)]
mod tests {
    use pipette_analyze::color::Token;

    use super::*;

    #[test]
    fn slices_go_counter_clockwise_from_three_o_clock() {
        let slice = |value| PieSlice {
            name: "a".into(),
            value,
            color: Color::Token(Token::Accent),
            tooltip: Tooltip::default(),
        };
        let data = PieData { slices: vec![slice(1.), slice(3.)] };
        let size = (100., 100.);
        // Up and right of the middle is the first quarter.
        assert_eq!(data.slice_at(size, 70., 30.), Some(0));
        assert_eq!(data.slice_at(size, 30., 30.), Some(1));
        assert_eq!(data.slice_at(size, 70., 70.), Some(1));
        assert_eq!(data.slice_at(size, 99., 1.), None);
    }
}
