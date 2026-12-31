// SPDX-License-Identifier: GPL-2.0-or-later
//! What a chart draws: its axes, series and tooltips, and where a value lies
//! in the plot. Everything is computed when the chart is built, off the
//! window's thread; drawing only reads it.

use std::sync::Arc;

use gpui_kit::SharedString;
use pipette_analyze::chart::{Axis, Tooltip, nearest_point};
use pipette_analyze::color::{Color, Token};

/// The room around the plot, in design pixels: the y axis labels on the left,
/// the x axis labels below.
pub const MARGIN_LEFT: f32 = 70.;
pub const MARGIN_RIGHT: f32 = 20.;
pub const MARGIN_TOP: f32 = 10.;
pub const MARGIN_BOTTOM: f32 = 30.;
/// The room over the plot for the name of the y axis.
const TITLE: f32 = 12.;
/// The least distance between two ticks of a y axis: a label and a gap.
const TICK_ROOM: f32 = 16.;
/// The room of a second y axis on the right.
pub const RIGHT_AXIS: f32 = 40.;
/// The share of a category's width left free on each side of its bars.
const BAR_GAP: f64 = 0.1;

/// The x axis.
pub enum XAxis {
    /// A number axis, such as time: `axis` places a value, `ticks` names some.
    Values { axis: Axis, ticks: Vec<(f64, SharedString)> },
    /// One band of equal width for each row; every `every`th is named, from
    /// the first.
    Bands { names: Vec<SharedString>, every: usize },
}

/// A y axis with the names of its ticks.
pub struct YAxis {
    pub axis: Axis,
    pub labels: Vec<SharedString>,
    /// The unit, written over the axis.
    pub title: Option<SharedString>,
}

impl YAxis {
    /// `axis` with its ticks named by `format`.
    pub fn new(axis: Axis, format: impl Fn(f64) -> String) -> Self {
        let labels = axis.ticks.iter().map(|&v| format(v).into()).collect();
        Self { axis, labels, title: None }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SeriesKind {
    /// A smooth line that never passes a point's value between two points.
    Line {
        width: f32,
        dashed: bool,
        /// The radius of a ring on every point.
        dots: Option<f32>,
        /// Whether the line bridges rows without a value.
        connect_gaps: bool,
    },
    /// Bars; `stacked` ones of one row lie on each other, the others side by
    /// side. `fills` gives rows colours of their own.
    Bars { fills: Vec<Color>, stacked: bool },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Left,
    Right,
}

pub struct Series {
    /// Names the series to the legend's owner.
    pub key: SharedString,
    pub name: SharedString,
    /// What the legend says on hover.
    pub description: Option<SharedString>,
    pub color: Color,
    pub side: Side,
    pub kind: SeriesKind,
    /// The value of each row.
    pub values: Vec<Option<f64>>,
    /// Kept in the legend, not drawn.
    pub hidden: bool,
}

/// A line across the plot with its name.
pub struct Reference {
    pub side: Side,
    pub y: f64,
    pub color: Color,
    pub name: SharedString,
    pub dashed: bool,
}

/// The tooltip of a row.
pub type TooltipFor = Arc<dyn Fn(usize) -> Tooltip + Send + Sync>;

/// One bar of a category chart.
pub struct Category {
    pub name: SharedString,
    pub value: f64,
    pub color: Color,
    pub tooltip: Tooltip,
}

/// The surface a chart lies on, which fills the rings of its points.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Ground {
    #[default]
    Surface,
    SurfaceAlt,
}

pub struct ChartData {
    pub ground: Ground,
    pub x: XAxis,
    /// The x of each row, ascending; the row's index for [`XAxis::Bands`].
    pub xs: Vec<f64>,
    pub left: YAxis,
    pub right: Option<YAxis>,
    pub series: Vec<Series>,
    pub references: Vec<Reference>,
    pub legend: bool,
    pub tooltip: TooltipFor,
}

/// The plot inside a chart of a size, in design pixels from the chart's
/// corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plot {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Plot {
    pub fn right(&self) -> f32 {
        self.left + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.top + self.height
    }

    /// Where `value` of `axis` lies.
    pub fn y(&self, axis: &Axis, value: f64) -> f32 {
        self.bottom() - self.height * axis.position(value) as f32
    }
}

/// The bar of one series in one row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub series: usize,
    pub row: usize,
    pub left: f32,
    pub width: f32,
    pub top: f32,
    pub bottom: f32,
}

impl ChartData {
    /// One bar for each category over the axis `left`, every `every`th of
    /// them named.
    pub fn categories(categories: Vec<Category>, left: YAxis, every: usize) -> Self {
        let series = Series {
            key: SharedString::default(),
            name: SharedString::default(),
            description: None,
            color: categories.first().map_or(Color::Token(Token::Accent), |c| c.color),
            side: Side::Left,
            kind: SeriesKind::Bars { fills: categories.iter().map(|c| c.color).collect(), stacked: false },
            values: categories.iter().map(|c| Some(c.value)).collect(),
            hidden: false,
        };
        let names = categories.iter().map(|c| c.name.clone()).collect();
        let xs = (0..categories.len()).map(|i| i as f64).collect();
        let tooltips: Vec<Tooltip> = categories.into_iter().map(|c| c.tooltip).collect();
        Self {
            ground: Ground::default(),
            x: XAxis::Bands { names, every },
            xs,
            left,
            right: None,
            series: vec![series],
            references: Vec::new(),
            legend: false,
            tooltip: Arc::new(move |row| tooltips.get(row).cloned().unwrap_or_default()),
        }
    }

    pub fn plot(&self, width: f32, height: f32) -> Plot {
        let right = MARGIN_RIGHT + if self.right.is_some() { RIGHT_AXIS } else { 0. };
        let top = if self.left.title.is_some() { MARGIN_TOP + TITLE } else { MARGIN_TOP };
        Plot {
            left: MARGIN_LEFT,
            top,
            width: (width - MARGIN_LEFT - right).max(1.),
            height: (height - top - MARGIN_BOTTOM).max(1.),
        }
    }

    pub fn y_axis(&self, side: Side) -> &YAxis {
        match (side, &self.right) {
            (Side::Right, Some(right)) => right,
            _ => &self.left,
        }
    }

    /// The ticks of `side` to draw in `plot`: from the highest down, each
    /// that has room under the one drawn before it (the web app's chart
    /// library drops overlapping labels the same way).
    pub fn shown_ticks(&self, plot: &Plot, side: Side) -> Vec<usize> {
        let axis = &self.y_axis(side).axis;
        let mut shown: Vec<usize> = Vec::new();
        let mut above = f32::NEG_INFINITY;
        for index in (0..axis.ticks.len()).rev() {
            let y = plot.y(axis, axis.ticks[index]);
            if y - above >= TICK_ROOM {
                shown.push(index);
                above = y;
            }
        }
        shown
    }

    /// The x of the row `row` in `plot`: a band's middle.
    pub fn x_of_row(&self, plot: &Plot, row: usize) -> f32 {
        let across = match &self.x {
            XAxis::Values { axis, .. } => axis.position(self.xs.get(row).copied().unwrap_or(0.)),
            XAxis::Bands { names, .. } => (row as f64 + 0.5) / names.len().max(1) as f64,
        };
        plot.left + plot.width * across as f32
    }

    /// The x of the value `x` of a number axis.
    pub fn x_of_value(&self, plot: &Plot, x: f64) -> f32 {
        match &self.x {
            XAxis::Values { axis, .. } => plot.left + plot.width * axis.position(x) as f32,
            XAxis::Bands { .. } => self.x_of_row(plot, x as usize),
        }
    }

    /// The row the pointer at `x`, `y` is about; `None` outside the plot.
    pub fn row_at(&self, plot: &Plot, x: f32, y: f32) -> Option<usize> {
        if x < plot.left || x > plot.right() || y < plot.top || y > plot.bottom() || self.xs.is_empty() {
            return None;
        }
        let across = f64::from((x - plot.left) / plot.width);
        match &self.x {
            XAxis::Values { axis, .. } => nearest_point(&self.xs, |x| *x, axis.value_at(across)),
            XAxis::Bands { names, .. } => {
                let row = (across * names.len() as f64) as usize;
                Some(row.min(names.len().saturating_sub(1)))
            }
        }
    }

    /// The width of a band, or of the narrowest step between rows of a number
    /// axis.
    pub fn band_width(&self, plot: &Plot) -> f32 {
        match &self.x {
            XAxis::Bands { names, .. } => plot.width / names.len().max(1) as f32,
            XAxis::Values { .. } => (1..self.xs.len())
                .map(|i| self.x_of_row(plot, i) - self.x_of_row(plot, i - 1))
                .fold(plot.width, f32::min),
        }
    }

    /// The bars of every shown series: stacked ones share a column, each
    /// other series has its own.
    pub fn bars(&self, plot: &Plot) -> Vec<Bar> {
        let bars: Vec<(usize, &Series, bool)> = self
            .series
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.hidden)
            .filter_map(|(i, s)| match s.kind {
                SeriesKind::Bars { stacked, .. } => Some((i, s, stacked)),
                SeriesKind::Line { .. } => None,
            })
            .collect();
        let stack = bars.iter().any(|b| b.2);
        let columns = bars.iter().filter(|b| !b.2).count() + usize::from(stack);
        if columns == 0 {
            return Vec::new();
        }
        let band = self.band_width(plot);
        let inner = (f64::from(band) * (1. - 2. * BAR_GAP)) as f32;
        let width = inner / columns as f32;
        let mut out = Vec::new();
        for row in 0..self.xs.len() {
            let start = self.x_of_row(plot, row) - inner / 2.;
            // The top of the stack so far, as a value.
            let mut under = 0.;
            let mut column = usize::from(stack);
            for &(series, s, stacked) in &bars {
                let Some(value) = s.values.get(row).copied().flatten() else { continue };
                let axis = &self.y_axis(s.side).axis;
                let zero = axis.min.max(0.);
                let (from, to, at) = if stacked {
                    let from = under;
                    under += value;
                    (from, under, 0)
                } else {
                    column += 1;
                    (zero, value, column - 1)
                };
                let (a, b) = (plot.y(axis, from.max(axis.min)), plot.y(axis, to.max(axis.min)));
                out.push(Bar {
                    series,
                    row,
                    left: start + width * at as f32,
                    width,
                    top: a.min(b),
                    bottom: a.max(b),
                });
            }
        }
        out
    }

    /// The runs of `series` as points in `plot`: a line is drawn through each.
    pub fn runs(&self, plot: &Plot, series: &Series) -> Vec<Vec<(f32, f32)>> {
        let connect = matches!(series.kind, SeriesKind::Line { connect_gaps: true, .. });
        let axis = &self.y_axis(series.side).axis;
        let mut runs = vec![Vec::new()];
        for (row, value) in series.values.iter().enumerate().take(self.xs.len()) {
            match value {
                Some(v) => {
                    if let Some(run) = runs.last_mut() {
                        run.push((self.x_of_row(plot, row), plot.y(axis, *v)));
                    }
                }
                None if !connect => runs.push(Vec::new()),
                None => {}
            }
        }
        runs.retain(|run| !run.is_empty());
        runs
    }
}

#[cfg(test)]
#[path = "data_tests.rs"]
mod tests;
