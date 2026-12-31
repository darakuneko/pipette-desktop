// SPDX-License-Identifier: GPL-2.0-or-later
//! The line charts of the history (WpmTrendChart.tsx and
//! AccuracyTrendChart.tsx): grid, axes, smooth lines with dots, a legend and
//! the values of the x nearest the pointer.

use std::rc::Rc;

use gpui_kit::{
    App, BorderStyle, Bounds, Hsla, MouseMoveEvent, ParentElement as _, PathBuilder, Pixels, Point, Rgba,
    SharedString, Styled as _, TextAlign, TextRun, Window, canvas, div, point, px, quad, size,
};

use super::tip::{OnTip, Tip};
use crate::metrics::{REM_PX, rem, space};
use crate::theme::ActivePalette as _;

/// The chart's margins and axis room, in design pixels.
const LEFT: f32 = 50.;
const RIGHT: f32 = 20.;
const TOP: f32 = 10.;
const BOTTOM: f32 = 20.;
const TICK_FONT: f32 = 11.;
const LEGEND_FONT: f32 = 12.;
/// The radius of a point's ring and its width.
const DOT: f32 = 4.;
const DOT_RING: f32 = 2.;
/// The grid lines between the ends of an axis.
const TICKS: usize = 4;

pub(super) struct Series {
    pub label: SharedString,
    pub color: Rgba,
    /// By increasing `x`.
    pub points: Vec<(f64, f64)>,
}

/// What a chart draws and how its values read.
pub(super) struct Chart {
    pub series: Vec<Series>,
    pub y: (f64, f64),
    /// The label of a value on the y axis.
    pub y_label: fn(f64) -> String,
    /// The labels of an x on the axis and in the bubble.
    pub x_label: Rc<dyn Fn(f64) -> String>,
    pub x_title: Rc<dyn Fn(f64) -> String>,
}

/// A step of 1, 2, 2.5 or 5 times a power of ten that takes `span` in about
/// [`TICKS`] steps.
fn nice_step(span: f64) -> f64 {
    let rough = (span / TICKS as f64).max(f64::MIN_POSITIVE);
    let power = 10_f64.powf(rough.log10().floor());
    let unit = rough / power;
    let nice = [1., 2., 2.5, 5., 10.].into_iter().find(|n| unit <= *n + 1e-9).unwrap_or(10.);
    nice * power
}

/// The top of an axis starting at 0 that holds `max`.
pub(super) fn nice_top(max: f64) -> f64 {
    if max <= 0. {
        return TICKS as f64;
    }
    let step = nice_step(max);
    (max / step).ceil() * step
}

/// The values of the y grid lines, from the bottom.
fn y_ticks((low, high): (f64, f64)) -> Vec<f64> {
    let step = nice_step(high - low);
    let count = ((high - low) / step).round().max(1.) as usize;
    (0..=count).map(|i| low + step * i as f64).filter(|v| *v <= high + step * 1e-6).collect()
}

/// The slopes of a monotone cubic through `points` (Fritsch and Carlson),
/// which never passes a point's value between two of them.
fn slopes(points: &[Point<Pixels>]) -> Vec<f32> {
    let n = points.len();
    let secant = |i: usize| {
        let (a, b) = (points[i], points[i + 1]);
        let dx = (b.x - a.x).as_f32();
        if dx == 0. { 0. } else { (b.y - a.y).as_f32() / dx }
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

struct Plot {
    bounds: Bounds<Pixels>,
    x: (f64, f64),
    y: (f64, f64),
}

impl Plot {
    fn at(&self, x: f64, y: f64) -> Point<Pixels> {
        let across = if self.x.1 > self.x.0 { (x - self.x.0) / (self.x.1 - self.x.0) } else { 0.5 };
        let up = if self.y.1 > self.y.0 { (y - self.y.0) / (self.y.1 - self.y.0) } else { 0. };
        point(
            self.bounds.left() + self.bounds.size.width * across as f32,
            self.bounds.bottom() - self.bounds.size.height * up as f32,
        )
    }
}

fn text(
    text: String,
    at: Point<Pixels>,
    align: f32,
    color: Rgba,
    zoom: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let size = px(TICK_FONT * zoom);
    let run = TextRun {
        len: text.len(),
        font: window.text_style().font(),
        color: Hsla::from(color),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(text.into(), size, &[run], None);
    let origin = point(at.x - line.width * align, at.y - size / 2.);
    if let Err(err) = line.paint(origin, size, TextAlign::Left, None, window, cx) {
        log::warn!("[typing-test] an axis label could not be drawn: {err}");
    }
}

fn stroke(points: &[Point<Pixels>], width: Pixels, color: Rgba, dashed: bool, window: &mut Window) {
    let Some((&first, rest)) = points.split_first() else { return };
    let mut path = PathBuilder::stroke(width);
    if dashed {
        path = path.dash_array(&[width * 3., width * 3.]);
    }
    path.move_to(first);
    for &to in rest {
        path.line_to(to);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn curve(points: &[Point<Pixels>], width: Pixels, color: Rgba, window: &mut Window) {
    let Some(&first) = points.first() else { return };
    let slopes = slopes(points);
    let mut path = PathBuilder::stroke(width);
    path.move_to(first);
    for i in 1..points.len() {
        let (a, b) = (points[i - 1], points[i]);
        let third = (b.x - a.x) / 3.;
        let one = point(a.x + third, a.y + third * slopes[i - 1]);
        let two = point(b.x - third, b.y - third * slopes[i]);
        path.cubic_bezier_to(b, one, two);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn paint(chart: &Chart, bounds: Bounds<Pixels>, zoom: f32, window: &mut Window, cx: &mut App) -> Plot {
    let palette = cx.palette();
    let xs = chart.series.iter().flat_map(|s| s.points.iter().map(|p| p.0));
    let x = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| (low.min(x), high.max(x)));
    let plot = Plot {
        bounds: Bounds::new(
            bounds.origin + point(px(LEFT * zoom), px(TOP * zoom)),
            size(
                (bounds.size.width - px((LEFT + RIGHT) * zoom)).max(px(1.)),
                (bounds.size.height - px((TOP + BOTTOM) * zoom)).max(px(1.)),
            ),
        ),
        x,
        y: chart.y,
    };
    let area = plot.bounds;
    let line = px(zoom);
    for value in y_ticks(chart.y) {
        let at = plot.at(plot.x.0, value).y;
        stroke(&[point(area.left(), at), point(area.right(), at)], line, palette.edge, true, window);
        let label = point(area.left() - px(6. * zoom), at);
        text((chart.y_label)(value), label, 1., palette.content_muted, zoom, window, cx);
    }
    let mut last = String::new();
    for i in 0..=TICKS {
        let value = plot.x.0 + (plot.x.1 - plot.x.0) * i as f64 / TICKS as f64;
        let at = plot.at(value, chart.y.0).x;
        stroke(&[point(at, area.top()), point(at, area.bottom())], line, palette.edge, true, window);
        let label = (chart.x_label)(value);
        if label != last {
            let position = point(at, area.bottom() + px(11. * zoom));
            // The ends keep their labels inside the chart.
            let align = match i {
                0 => 0.3,
                TICKS => 0.8,
                _ => 0.5,
            };
            text(label.clone(), position, align, palette.content_muted, zoom, window, cx);
        }
        last = label;
    }
    stroke(
        &[point(area.left(), area.top()), point(area.left(), area.bottom())],
        line,
        palette.edge,
        false,
        window,
    );
    stroke(
        &[point(area.left(), area.bottom()), point(area.right(), area.bottom())],
        line,
        palette.edge,
        false,
        window,
    );
    for series in &chart.series {
        let points: Vec<Point<Pixels>> = series.points.iter().map(|&(x, y)| plot.at(x, y)).collect();
        curve(&points, px(2. * zoom), series.color, window);
        for &at in &points {
            let radius = px(DOT * zoom);
            let dot = Bounds::new(at - point(radius, radius), size(radius * 2., radius * 2.));
            let (fill, ring) = (palette.surface_alt, px(DOT_RING * zoom));
            window.paint_quad(quad(dot, radius, fill, ring, series.color, BorderStyle::default()));
        }
    }
    plot
}

/// The values of every series at the x nearest `position`.
fn nearest(chart: &Chart, plot: &Plot, position: Point<Pixels>) -> Option<SharedString> {
    let xs = chart.series.iter().flat_map(|s| s.points.iter().map(|p| p.0));
    let distance = |x: f64| (plot.at(x, chart.y.0).x - position.x).abs().as_f32();
    let x = xs.min_by(|a, b| distance(*a).total_cmp(&distance(*b)))?;
    let mut content = (chart.x_title)(x);
    for series in &chart.series {
        if let Some(&(_, y)) = series.points.iter().find(|p| p.0 == x) {
            content.push_str(&format!("\n{}: {}", series.label, (chart.y_label)(y)));
        }
    }
    Some(content.into())
}

/// The chart, `height` design pixels high, with a legend under it when it has
/// more than one series.
pub(super) fn line_chart(
    source: usize,
    chart: Chart,
    height: f32,
    tip: OnTip,
    window: &Window,
) -> gpui_kit::Div {
    let zoom = window.rem_size().as_f32() / REM_PX;
    let chart = Rc::new(chart);
    let legend = (chart.series.len() > 1).then(|| {
        // By name, not in the order the lines are drawn in.
        let mut named: Vec<&Series> = chart.series.iter().collect();
        named.sort_by(|a, b| a.label.cmp(&b.label));
        div().flex().justify_center().gap(space(3.)).text_size(rem(LEGEND_FONT)).children(
            named.into_iter().map(|series| {
                div()
                    .flex()
                    .items_center()
                    .gap(space(1.))
                    .text_color(series.color)
                    .child(div().size(rem(8.)).rounded_full().bg(series.color))
                    .child(series.label.clone())
            }),
        )
    });
    let drawn = Rc::clone(&chart);
    let plot = canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let plot = paint(&drawn, bounds, zoom, window, cx);
            let chart = Rc::clone(&drawn);
            let tip = Rc::clone(&tip);
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if !phase.bubble() {
                    return;
                }
                let text = bounds.contains(&event.position).then(|| nearest(&chart, &plot, event.position));
                let at = event.position;
                tip(source, text.flatten().map(|text| Tip { source, text, at }), cx);
            });
        },
    )
    .w_full()
    .h(rem(height));
    div().flex().flex_col().w_full().child(plot).children(legend)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axis_ends_on_a_round_number() {
        assert_eq!([nice_top(0.), nice_top(7.), nice_top(83.), nice_top(100.)], [4., 8., 100., 100.]);
        assert_eq!(y_ticks((0., 100.)), [0., 25., 50., 75., 100.]);
        assert_eq!(y_ticks((90., 100.)), [90., 92.5, 95., 97.5, 100.]);
    }

    #[test]
    fn a_flat_stretch_stays_flat() {
        let points = [point(px(0.), px(5.)), point(px(10.), px(5.)), point(px(20.), px(9.))];
        assert_eq!(slopes(&points)[..2], [0., 0.]);
    }
}
