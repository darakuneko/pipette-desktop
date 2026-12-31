// SPDX-License-Identifier: GPL-2.0-or-later
//! Bars lying down, one row to a name, over a number axis.

use std::sync::Arc;

use gpui_kit::{
    App, Entity, HitboxBehavior, InteractiveElement as _, IntoElement, MouseMoveEvent, ParentElement as _,
    PathBuilder, SharedString, Styled as _, TestSupportExt as _, Window, canvas, div, fill, px,
};
use pipette_analyze::chart::{Axis, Tooltip};
use pipette_analyze::color::Color;

use super::paint::{Frame, text};
use super::resolve;
use super::tip::{ChartTip, Hover};
use crate::metrics::{REM_PX, rem};
use crate::theme::ActivePalette as _;

/// The room above the plot, right of it and below it.
const TOP: f32 = 8.;
const RIGHT: f32 = 16.;
const BOTTOM: f32 = 38.;
/// The room a label at a bar's end takes right of the plot.
const END: f32 = 40.;
/// The share of a row left free above and below its bar.
const BAR_GAP: f32 = 0.1;

/// A stretch of a row from one value to another.
pub struct HBar {
    pub from: f64,
    pub to: f64,
    pub color: Color,
}

pub struct HBarData {
    /// The row names; a line break gives a name two lines.
    pub names: Vec<SharedString>,
    /// The bars of each row.
    pub bars: Vec<Vec<HBar>>,
    pub axis: Axis,
    /// The names of the axis' ticks.
    pub ticks: Vec<SharedString>,
    pub tooltips: Vec<Tooltip>,
    /// The room of the names.
    pub names_width: f32,
    /// The size of the names and the ticks.
    pub font: f32,
    /// What is written after each row's bars; empty writes nothing.
    pub ends: Vec<SharedString>,
    /// Whether every row has a grid line.
    pub row_lines: bool,
}

impl HBarData {
    fn right(&self) -> f32 {
        if self.ends.is_empty() { RIGHT } else { RIGHT + END }
    }

    /// The row at `y` of a chart `height` high.
    pub fn row_at(&self, height: f32, y: f32) -> Option<usize> {
        let band = (height - TOP - BOTTOM) / self.names.len().max(1) as f32;
        let row = ((y - TOP) / band).floor();
        (row >= 0.0 && (row as usize) < self.names.len()).then_some(row as usize)
    }
}

fn line(frame: Frame, from: (f32, f32), to: (f32, f32), dashed: bool, window: &mut Window, cx: &App) {
    let mut path = PathBuilder::stroke(px(frame.zoom));
    if dashed {
        path = path.dash_array(&[px(3. * frame.zoom), px(3. * frame.zoom)]);
    }
    path.move_to(frame.at(from.0, from.1));
    path.line_to(frame.at(to.0, to.1));
    if let Ok(path) = path.build() {
        window.paint_path(path, cx.palette().edge);
    }
}

fn paint(data: &HBarData, (width, height): (f32, f32), frame: Frame, window: &mut Window, cx: &mut App) {
    let muted = cx.palette().content_muted;
    let (left, font) = (data.names_width, data.font);
    let (right, bottom) = (width - data.right(), height - BOTTOM);
    let band = (bottom - TOP) / data.names.len().max(1) as f32;
    let across = |value: f64| left + (right - left) * data.axis.position(value) as f32;
    for (value, name) in data.axis.ticks.iter().zip(&data.ticks) {
        let x = across(*value);
        line(frame, (x, TOP), (x, bottom), true, window, cx);
        line(frame, (x, bottom), (x, bottom + 6.), false, window, cx);
        text(name, (x, bottom + 8. + font / 2.), 0.5, font, muted, width, frame, window, cx);
    }
    for (row, name) in data.names.iter().enumerate() {
        let middle = TOP + band * (row as f32 + 0.5);
        if data.row_lines {
            line(frame, (left, middle), (right, middle), true, window, cx);
        }
        line(frame, (left - 6., middle), (left, middle), false, window, cx);
        let lines: Vec<&str> = name.split('\n').collect();
        let tall = font + 2.;
        for (index, part) in lines.iter().enumerate() {
            let y = middle + tall * (index as f32 - (lines.len() - 1) as f32 / 2.);
            let part = SharedString::from((*part).to_owned());
            text(&part, (left - 8., y), 1., font, muted, width, frame, window, cx);
        }
        let thick = band * (1. - 2. * BAR_GAP);
        let mut end = left;
        for bar in data.bars.get(row).into_iter().flatten() {
            let (a, b) = (across(bar.from), across(bar.to));
            let (from, to) = (a.min(b), a.max(b));
            end = end.max(to);
            let bounds = frame.bounds(from, middle - thick / 2., to - from, thick);
            window.paint_quad(fill(bounds, resolve(bar.color, cx)));
        }
        if let Some(label) = data.ends.get(row) {
            text(label, (end + 5., middle), 0., font, muted, width, frame, window, cx);
        }
    }
    line(frame, (left, TOP), (left, bottom), false, window, cx);
    line(frame, (left, bottom), (right, bottom), false, window, cx);
}

/// The bars `data` in a chart `height` design pixels high. `id` names it; its
/// tooltip goes to `tip`.
pub fn hbar(
    id: SharedString,
    data: &Arc<HBarData>,
    height: f32,
    tip: &Entity<ChartTip>,
) -> impl IntoElement + use<> {
    let (drawn, tip, owner) = (Arc::clone(data), tip.clone(), id.clone());
    let area = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let zoom = window.rem_size().as_f32() / REM_PX;
            let frame = Frame { origin: bounds.origin, zoom };
            let size = (bounds.size.width.as_f32() / zoom, bounds.size.height.as_f32() / zoom);
            paint(&drawn, size, frame, window, cx);
            let (data, tip, owner) = (Arc::clone(&drawn), tip.clone(), owner.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                let (_, y) = frame.design(event.position);
                let row = hitbox.is_hovered(window).then(|| data.row_at(size.1, y)).flatten();
                let Some(row) = row else {
                    if tip.read(cx).is_owned_by(&owner) {
                        tip.update(cx, ChartTip::clear);
                    }
                    return;
                };
                if !tip.read(cx).is_at(&owner, row) {
                    let band = (size.1 - TOP - BOTTOM) / data.names.len().max(1) as f32;
                    let (left, width) = (data.names_width, size.0 - data.names_width - data.right());
                    let cursor = frame.bounds(left, TOP + band * row as f32, width, band);
                    let hover = Hover {
                        owner: owner.clone(),
                        row,
                        at: event.position,
                        tooltip: data.tooltips.get(row).cloned().unwrap_or_default(),
                        dots: Vec::new(),
                        cursor: Some(cursor),
                    };
                    tip.update(cx, |tip, cx| tip.show(hover, cx));
                }
            });
        },
    )
    .size_full();
    div().id(id).test_support().w_full().h(rem(height)).flex_shrink_0().child(area)
}
