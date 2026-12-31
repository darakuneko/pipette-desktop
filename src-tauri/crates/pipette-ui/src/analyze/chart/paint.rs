// SPDX-License-Identifier: GPL-2.0-or-later
//! Drawing a chart: grid, axes, bars, reference lines, lines and dots.

use gpui_kit::{
    App, BorderStyle, Bounds, Hsla, PathBuilder, Pixels, Point, Rgba, SharedString, TextAlign, TextRun,
    Window, point, px, quad, size,
};
use pipette_analyze::color::CHART_TICK_FONT_SIZE;

use super::data::{ChartData, Ground, Plot, SeriesKind, Side, XAxis};
use super::resolve;
use crate::theme::ActivePalette as _;

/// The length of a tick mark and the gap between it and its name.
const TICK: f32 = 6.;
const TICK_GAP: f32 = 2.;

/// Maps design pixels of the chart to window pixels.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub origin: Point<Pixels>,
    pub zoom: f32,
}

impl Frame {
    pub fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        self.origin + point(px(x * self.zoom), px(y * self.zoom))
    }

    pub fn bounds(&self, left: f32, top: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(self.at(left, top), size(px(width * self.zoom), px(height * self.zoom)))
    }

    /// `position` in design pixels from the chart's corner.
    pub fn design(&self, position: Point<Pixels>) -> (f32, f32) {
        let relative = position - self.origin;
        (relative.x.as_f32() / self.zoom, relative.y.as_f32() / self.zoom)
    }
}

/// Text of `size` design pixels whose point `align` (0 left, 1 right) is at
/// `x`, centred on `y` and kept within `within`.
#[allow(clippy::too_many_arguments)]
pub(super) fn text(
    content: &SharedString,
    (x, y): (f32, f32),
    align: f32,
    size: f32,
    color: Rgba,
    within: f32,
    frame: Frame,
    window: &mut Window,
    cx: &mut App,
) {
    let font_size = px(size * frame.zoom);
    let run = TextRun {
        len: content.len(),
        font: window.text_style().font(),
        color: Hsla::from(color),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(content.clone(), font_size, &[run], None);
    let width = line.width.as_f32() / frame.zoom;
    let left = (x - width * align).min(within - width).max(0.);
    let origin = frame.at(left, y - size / 2.);
    if let Err(err) = line.paint(origin, font_size, TextAlign::Left, None, window, cx) {
        log::warn!("[analyze] a chart label could not be drawn: {err}");
    }
}

fn line(points: &[Point<Pixels>], width: Pixels, color: Rgba, dash: Option<Pixels>, window: &mut Window) {
    let Some((&first, rest)) = points.split_first() else { return };
    let mut path = PathBuilder::stroke(width);
    if let Some(dash) = dash {
        path = path.dash_array(&[dash, dash]);
    }
    path.move_to(first);
    for &to in rest {
        path.line_to(to);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// The slopes of a monotone cubic through `points` (Fritsch and Carlson),
/// which never passes a point's value between two of them.
fn slopes(points: &[(f32, f32)]) -> Vec<f32> {
    let n = points.len();
    let secant = |i: usize| {
        let (a, b) = (points[i], points[i + 1]);
        if b.0 == a.0 { 0. } else { (b.1 - a.1) / (b.0 - a.0) }
    };
    let mut slopes: Vec<f32> = (0..n)
        .map(|i| match i {
            0 if n > 1 => secant(0),
            0 => 0.,
            _ if i == n - 1 => secant(n - 2),
            _ => {
                let (a, b) = (secant(i - 1), secant(i));
                if a * b <= 0. { 0. } else { (a + b) / 2. }
            }
        })
        .collect();
    for i in 0..n.saturating_sub(1) {
        let s = secant(i);
        if s == 0. {
            (slopes[i], slopes[i + 1]) = (0., 0.);
            continue;
        }
        let (a, b) = (slopes[i] / s, slopes[i + 1] / s);
        let length = a.hypot(b);
        if length > 3. {
            (slopes[i], slopes[i + 1]) = (3. * a / length * s, 3. * b / length * s);
        }
    }
    slopes
}

fn curve(points: &[(f32, f32)], width: f32, color: Rgba, dashed: bool, frame: Frame, window: &mut Window) {
    let Some(&(x, y)) = points.first() else { return };
    let slopes = slopes(points);
    let mut path = PathBuilder::stroke(px(width * frame.zoom));
    if dashed {
        path = path.dash_array(&[px(4. * frame.zoom), px(3. * frame.zoom)]);
    }
    path.move_to(frame.at(x, y));
    for i in 1..points.len() {
        let (a, b) = (points[i - 1], points[i]);
        let third = (b.0 - a.0) / 3.;
        let one = frame.at(a.0 + third, a.1 + third * slopes[i - 1]);
        let two = frame.at(b.0 - third, b.1 - third * slopes[i]);
        path.cubic_bezier_to(frame.at(b.0, b.1), one, two);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

pub(super) fn dot(
    center: Point<Pixels>,
    radius: Pixels,
    ring: Pixels,
    fill: Rgba,
    color: Rgba,
    window: &mut Window,
) {
    let bounds = Bounds::new(center - point(radius, radius), size(radius * 2., radius * 2.));
    window.paint_quad(quad(bounds, radius, fill, ring, color, BorderStyle::default()));
}

/// The x ticks: where each is and its name.
fn x_ticks(data: &ChartData, plot: &Plot) -> Vec<(f32, SharedString)> {
    match &data.x {
        XAxis::Values { ticks, .. } => {
            ticks.iter().map(|(value, name)| (data.x_of_value(plot, *value), name.clone())).collect()
        }
        XAxis::Bands { names, every } => names
            .iter()
            .enumerate()
            .step_by((*every).max(1))
            .map(|(row, name)| (data.x_of_row(plot, row), name.clone()))
            .collect(),
    }
}

/// Which of the labels `spans` (centre and width, left to right) are written:
/// from the last one back, each that ends left of the one written after it,
/// as the web app's chart library drops names that would run into each other.
fn apart(spans: &[(f32, f32)]) -> Vec<bool> {
    let mut left = f32::INFINITY;
    let mut shown: Vec<bool> = spans
        .iter()
        .rev()
        .map(|&(centre, width)| {
            let fits = centre + width / 2. + TICK_GAP <= left;
            if fits {
                left = centre - width / 2.;
            }
            fits
        })
        .collect();
    shown.reverse();
    shown
}

/// The width of `content` in design pixels.
fn text_width(content: &SharedString, size: f32, frame: Frame, window: &Window) -> f32 {
    let run = TextRun {
        len: content.len(),
        font: window.text_style().font(),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(content.clone(), px(size * frame.zoom), &[run], None);
    line.width.as_f32() / frame.zoom
}

fn grid(data: &ChartData, plot: &Plot, width: f32, frame: Frame, window: &mut Window, cx: &mut App) {
    let palette = cx.palette();
    let (thin, dash) = (px(frame.zoom), Some(px(3. * frame.zoom)));
    let ticks = x_ticks(data, plot);
    let mut label = |content: &SharedString, at, align, window: &mut Window| {
        text(content, at, align, CHART_TICK_FONT_SIZE, palette.content_muted, width, frame, window, cx);
    };
    for index in data.shown_ticks(plot, Side::Left) {
        let (value, name) = (data.left.axis.ticks[index], &data.left.labels[index]);
        let y = plot.y(&data.left.axis, value);
        line(&[frame.at(plot.left, y), frame.at(plot.right(), y)], thin, palette.edge, dash, window);
        line(&[frame.at(plot.left - TICK, y), frame.at(plot.left, y)], thin, palette.edge, None, window);
        label(name, (plot.left - TICK - TICK_GAP, y), 1., window);
    }
    if let Some(right) = &data.right {
        for index in data.shown_ticks(plot, Side::Right) {
            let (value, name) = (right.axis.ticks[index], &right.labels[index]);
            let y = plot.y(&right.axis, value);
            line(
                &[frame.at(plot.right(), y), frame.at(plot.right() + TICK, y)],
                thin,
                palette.edge,
                None,
                window,
            );
            label(name, (plot.right() + TICK + TICK_GAP, y), 0., window);
        }
        let ends = [frame.at(plot.right(), plot.top), frame.at(plot.right(), plot.bottom())];
        line(&ends, thin, palette.edge, None, window);
    }
    // Only names of bands can run into each other; the ticks of a number
    // axis are few.
    let named = match data.x {
        XAxis::Bands { .. } => {
            let spans: Vec<(f32, f32)> = ticks
                .iter()
                .map(|(x, name)| (*x, text_width(name, CHART_TICK_FONT_SIZE, frame, window)))
                .collect();
            apart(&spans)
        }
        XAxis::Values { .. } => vec![true; ticks.len()],
    };
    for ((x, name), named) in ticks.iter().zip(named) {
        line(&[frame.at(*x, plot.top), frame.at(*x, plot.bottom())], thin, palette.edge, dash, window);
        if !named {
            continue;
        }
        line(
            &[frame.at(*x, plot.bottom()), frame.at(*x, plot.bottom() + TICK)],
            thin,
            palette.edge,
            None,
            window,
        );
        label(name, (*x, plot.bottom() + TICK + TICK_GAP + CHART_TICK_FONT_SIZE / 2.), 0.5, window);
    }
    if let Some(title) = &data.left.title {
        label(title, (0., plot.top - CHART_TICK_FONT_SIZE), 0., window);
    }
    let corner = frame.at(plot.left, plot.bottom());
    line(&[frame.at(plot.left, plot.top), corner], thin, palette.edge, None, window);
    line(&[corner, frame.at(plot.right(), plot.bottom())], thin, palette.edge, None, window);
}

/// Draws `data` in a chart `width` by `height` design pixels.
pub(super) fn paint(
    data: &ChartData,
    (width, height): (f32, f32),
    frame: Frame,
    window: &mut Window,
    cx: &mut App,
) {
    let plot = data.plot(width, height);
    grid(data, &plot, width, frame, window, cx);
    for bar in data.bars(&plot) {
        let Some(series) = data.series.get(bar.series) else { continue };
        let fill = match &series.kind {
            SeriesKind::Bars { fills, .. } => fills.get(bar.row).copied().unwrap_or(series.color),
            SeriesKind::Line { .. } => series.color,
        };
        let bounds = frame.bounds(bar.left, bar.top, bar.width, bar.bottom - bar.top);
        window.paint_quad(gpui_kit::fill(bounds, resolve(fill, cx)));
    }
    for reference in &data.references {
        let axis = &data.y_axis(reference.side).axis;
        if reference.y < axis.min || reference.y > axis.max {
            continue;
        }
        let y = plot.y(axis, reference.y);
        let color = resolve(reference.color, cx);
        let ends = [frame.at(plot.left, y), frame.at(plot.right(), y)];
        let dash = reference.dashed.then(|| px(4. * frame.zoom));
        line(&ends, px(frame.zoom), color, dash, window);
        let at = (plot.right() - 5., y + 4. + CHART_TICK_FONT_SIZE / 2.);
        text(&reference.name, at, 1., CHART_TICK_FONT_SIZE, color, width, frame, window, cx);
    }
    let fill = match data.ground {
        Ground::Surface => cx.palette().surface,
        Ground::SurfaceAlt => cx.palette().surface_alt,
    };
    for series in data.series.iter().filter(|s| !s.hidden) {
        let SeriesKind::Line { width, dashed, dots, .. } = series.kind else { continue };
        let color = resolve(series.color, cx);
        let runs = data.runs(&plot, series);
        for run in &runs {
            curve(run, width, color, dashed, frame, window);
        }
        if let Some(radius) = dots {
            let (radius, ring) = (px(radius * frame.zoom), px(width * frame.zoom));
            for &(x, y) in runs.iter().flatten() {
                dot(frame.at(x, y), radius, ring, fill, color, window);
            }
        }
    }
}

/// Where the hover marks of `row` go: a dot on every line, and the area the
/// row covers.
pub(super) fn hover_marks(
    data: &ChartData,
    plot: &Plot,
    row: usize,
    frame: Frame,
    cx: &App,
) -> (Vec<(Point<Pixels>, Rgba)>, Bounds<Pixels>) {
    let x = data.x_of_row(plot, row);
    let dots = data
        .series
        .iter()
        .filter(|s| !s.hidden && matches!(s.kind, SeriesKind::Line { .. }))
        .filter_map(|s| {
            let value = s.values.get(row).copied().flatten()?;
            let axis = &data.y_axis(s.side).axis;
            Some((frame.at(x, plot.y(axis, value)), resolve(s.color, cx)))
        })
        .collect();
    let bars = data.series.iter().any(|s| !s.hidden && matches!(s.kind, SeriesKind::Bars { .. }));
    let width = if bars { data.band_width(plot) } else { 1. };
    (dots, frame.bounds(x - width / 2., plot.top, width, plot.height))
}

#[cfg(test)]
mod tests {
    use super::{apart, slopes};

    #[test]
    fn a_flat_stretch_stays_flat() {
        assert_eq!(slopes(&[(0., 5.), (10., 5.), (20., 9.)])[..2], [0., 0.]);
    }

    #[test]
    fn names_that_would_touch_are_left_out_from_the_right() {
        assert_eq!(apart(&[(10., 30.), (30., 20.), (70., 20.)]), [false, true, true]);
        assert_eq!(apart(&[(10., 10.), (30., 10.)]), [true, true]);
        assert!(apart(&[]).is_empty());
    }
}
