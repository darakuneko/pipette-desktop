// SPDX-License-Identifier: GPL-2.0-or-later
//! The tile of an ISO or JIS Enter key: an L shape, drawn and clicked inside
//! its outline only.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, ClickEvent, ElementId, PathBuilder, Pixels, Point, Rgba, Role, SharedString, Window, canvas,
    div, point, relative,
};

use super::layouts::Outline;
use crate::components::RemStyled as _;
use crate::metrics::{RADIUS_PX, TEXT_2XS, to_pixels};
use crate::theme::ActivePalette as _;

/// The corners of the outline in window pixels.
fn corners(bounds: Bounds<Pixels>, outline: &Outline) -> [Point<Pixels>; 6] {
    outline.map(|(x, y)| bounds.origin + point(bounds.size.width * x as f32, bounds.size.height * y as f32))
}

/// Whether the point is inside the outline (even and odd crossings).
pub(super) fn contains(bounds: Bounds<Pixels>, outline: &Outline, at: Point<Pixels>) -> bool {
    let points = corners(bounds, outline);
    let mut inside = false;
    let mut last = points[points.len() - 1];
    for next in points {
        if (next.y > at.y) != (last.y > at.y) {
            let t = (at.y - next.y).as_f32() / (last.y - next.y).as_f32();
            if at.x.as_f32() < next.x.as_f32() + t * (last.x - next.x).as_f32() {
                inside = !inside;
            }
        }
        last = next;
    }
    inside
}

/// The outline filled; the corners it shares with its bounding box are round.
fn paint_shape(bounds: Bounds<Pixels>, outline: &Outline, color: Rgba, window: &mut Window) {
    let points = corners(bounds, outline);
    let radius = to_pixels(RADIUS_PX, window);
    let on_box = |(x, y): (f64, f64)| (x == 0. || x == 1.) && (y == 0. || y == 1.);
    let toward = |from: Point<Pixels>, to: Point<Pixels>| {
        let (dx, dy) = ((to.x - from.x).as_f32(), (to.y - from.y).as_f32());
        let length = (dx * dx + dy * dy).sqrt().max(1.);
        let step = radius.as_f32().min(length / 2.) / length;
        from + point((to.x - from.x) * step, (to.y - from.y) * step)
    };
    let mut path = PathBuilder::fill();
    for (i, &corner) in points.iter().enumerate() {
        let (before, after) = (points[(i + 5) % 6], points[(i + 1) % 6]);
        let (enter, leave) = if on_box(outline[i]) {
            (toward(corner, before), toward(corner, after))
        } else {
            (corner, corner)
        };
        if i == 0 {
            path.move_to(enter);
        } else {
            path.line_to(enter);
        }
        if enter != leave {
            path.curve_to(leave, corner);
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

pub(super) struct Stepped {
    pub(super) id: ElementId,
    pub(super) label: SharedString,
    pub(super) outline: Outline,
    pub(super) fill: Rgba,
    pub(super) text: Rgba,
    /// Where the tile was last drawn.
    pub(super) area: Rc<Cell<Bounds<Pixels>>>,
}

impl Stepped {
    /// The tile without its events, filling its parent.
    pub(super) fn element(self, cx: &App) -> gpui_kit::Stateful<gpui_kit::Div> {
        let Stepped { id, label, outline, fill, text, area } = self;
        let name = SharedString::from(label.replace('\n', " "));
        let accent = cx.palette().accent;
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name)
            .tab_index(0)
            .cursor_pointer()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .border_rem(1.)
            .border_color(crate::theme::color::with_alpha(accent, 0.))
            .focus(|style| style.border_color(accent))
            .text_size(TEXT_2XS)
            .line_height(relative(1.25))
            .text_color(text)
            .child(
                canvas(
                    move |bounds, _, _| area.set(bounds),
                    move |bounds, (), window, _| paint_shape(bounds, &outline, fill, window),
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .children(
                label.split('\n').take(4).map(|line| {
                    div().relative().whitespace_nowrap().child(SharedString::from(line.to_owned()))
                }),
            )
    }
}

/// Whether a click landed on the outline; one from the keyboard always does.
pub(super) fn clicked_inside(event: &ClickEvent, area: Bounds<Pixels>, outline: &Outline) -> bool {
    match event {
        ClickEvent::Mouse(mouse) => contains(area, outline, mouse.up.position),
        _ => true,
    }
}
