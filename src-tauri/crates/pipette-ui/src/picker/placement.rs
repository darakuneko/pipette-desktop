// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the entry hover bubble goes so that it does not cover the key or tile
//! it describes (entry-bubble-placement.ts), and how many columns it takes
//! (EntryHoverBubble.tsx). Lengths are design pixels of the window.

/// A rectangle in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub fn right(&self) -> f64 {
        self.left + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.top + self.height
    }
}

/// The gap between the bubble and its anchor.
pub const OFFSET: f64 = 8.;
/// The room the bubble keeps from the window's edges.
pub const MARGIN: f64 = 8.;
pub const MAX_COLUMNS: usize = 8;

/// The sides tried, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BesideSide {
    Top,
    Bottom,
    Right,
    Left,
}

const SIDES: [BesideSide; 4] = [BesideSide::Top, BesideSide::Bottom, BesideSide::Right, BesideSide::Left];

/// Slack for sub-pixel measurements.
const EPSILON: f64 = 0.001;

/// The start of a run of `size` centred on `center`, slid to stay inside the
/// margins of `extent`; `None` when it cannot fit.
fn aligned_start(center: f64, size: f64, extent: f64) -> Option<f64> {
    let max = extent - MARGIN - size;
    (max >= MARGIN - EPSILON).then(|| (center - size / 2.).max(MARGIN).min(max.max(MARGIN)))
}

fn overlaps(a: Area, top: f64, left: f64, (width, height): (f64, f64)) -> bool {
    left < a.right() && left + width > a.left && top < a.bottom() && top + height > a.top
}

fn candidate(
    side: BesideSide,
    anchor: Area,
    (width, height): (f64, f64),
    (window_width, window_height): (f64, f64),
) -> Option<(f64, f64)> {
    match side {
        BesideSide::Top | BesideSide::Bottom => {
            let top = match side {
                BesideSide::Top => anchor.top - OFFSET - height,
                _ => anchor.bottom() + OFFSET,
            };
            if top < MARGIN - EPSILON || top + height > window_height - MARGIN + EPSILON {
                return None;
            }
            Some((top, aligned_start(anchor.left + anchor.width / 2., width, window_width)?))
        }
        _ => {
            let left = match side {
                BesideSide::Left => anchor.left - OFFSET - width,
                _ => anchor.right() + OFFSET,
            };
            if left < MARGIN - EPSILON || left + width > window_width - MARGIN + EPSILON {
                return None;
            }
            Some((aligned_start(anchor.top + anchor.height / 2., height, window_height)?, left))
        }
    }
}

/// The first side where a bubble of `size` fits while touching the anchor and
/// not covering it: `(top, left, side)`.
pub fn place_beside(anchor: Area, size: (f64, f64), window: (f64, f64)) -> Option<(f64, f64, BesideSide)> {
    SIDES.into_iter().find_map(|side| {
        let (top, left) = candidate(side, anchor, size, window)?;
        (!overlaps(anchor, top, left, size)).then_some((top, left, side))
    })
}

/// The shared tooltips' place, above and centred, kept inside the window:
/// `(top, left)`.
pub fn top_center(anchor: Area, (width, height): (f64, f64), window: (f64, f64)) -> (f64, f64) {
    let clamp =
        |value: f64, size: f64, extent: f64| value.max(MARGIN).min(MARGIN.max(extent - size - MARGIN));
    let top = anchor.top - height - OFFSET;
    let left = anchor.left + anchor.width / 2. - width / 2.;
    (clamp(top, height, window.1), clamp(left, width, window.0))
}

fn tallest_space(anchor: Area, window_height: f64) -> f64 {
    (anchor.top - OFFSET - MARGIN).max(window_height - anchor.bottom() - OFFSET - MARGIN)
}

/// The column count to try after measuring a list `list_height` tall at
/// `current` columns with `available` height.
pub fn next_columns(current: usize, list_height: f64, available: f64) -> usize {
    if list_height <= available || available <= 0. || current >= MAX_COLUMNS {
        return current;
    }
    if current == 1 {
        let wanted = (list_height / available).ceil();
        return (wanted.max(2.) as usize).min(MAX_COLUMNS);
    }
    current + 1
}

/// The rows each column of `columns` takes.
pub fn rows_per_column(rows: usize, columns: usize) -> usize {
    rows.div_ceil(columns.max(1)).max(1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Columns are added until the list fits the window's height.
    Viewport,
    /// More columns are tried so that the bubble fits beside its anchor.
    Beside,
    /// Back to the window's columns, to be put above and centred.
    Fallback,
}

/// The bubble being laid out. Each step renders [`Layout::columns`] columns
/// and measures them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    stage: Stage,
    pub columns: usize,
    viewport_columns: usize,
    list_height: f64,
}

impl Default for Layout {
    fn default() -> Self {
        Self { stage: Stage::Viewport, columns: 1, viewport_columns: 1, list_height: 0. }
    }
}

/// What a step measures.
#[derive(Clone, Copy, Debug)]
pub struct Measurement {
    pub anchor: Area,
    /// The bubble at the current columns, capped at the window.
    pub bubble: (f64, f64),
    /// The list alone, not capped.
    pub list_height: f64,
    /// Heading, padding and border.
    pub chrome: f64,
    pub window: (f64, f64),
    /// The rows of a field table; `None` for a macro list, whose columns are
    /// not tied to a row count.
    pub table_rows: Option<usize>,
}

/// The next columns to measure, or the bubble's `(top, left)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Again(Layout),
    Done { columns: usize, top: f64, left: f64 },
}

/// Stages only move forward, so a bubble is measured a bounded number of
/// times.
pub fn step(layout: Layout, m: &Measurement) -> Step {
    if layout.stage == Stage::Viewport {
        let available = m.window.1 - 2. * MARGIN - m.chrome;
        let next = next_columns(layout.columns, m.list_height, available);
        if next != layout.columns {
            return Step::Again(Layout { columns: next, viewport_columns: next, ..layout });
        }
    }
    let viewport_columns = match layout.stage {
        Stage::Viewport => layout.columns,
        _ => layout.viewport_columns,
    };
    let center = || {
        let (top, left) = top_center(m.anchor, m.bubble, m.window);
        Step::Done { columns: layout.columns, top, left }
    };
    if layout.stage == Stage::Fallback {
        return center();
    }
    if let Some((top, left, _)) = place_beside(m.anchor, m.bubble, m.window) {
        return Step::Done { columns: layout.columns, top, left };
    }
    // More columns help only while they make the list shorter and change how
    // a table is cut.
    let shrank = layout.stage == Stage::Viewport || m.list_height < layout.list_height;
    let space = tallest_space(m.anchor, m.window.1) - m.chrome;
    let next = next_columns(layout.columns, m.list_height, space);
    let resplits =
        m.table_rows.is_none_or(|rows| rows_per_column(rows, next) != rows_per_column(rows, layout.columns));
    if shrank && next != layout.columns && resplits {
        let list_height = m.list_height;
        return Step::Again(Layout { stage: Stage::Beside, columns: next, viewport_columns, list_height });
    }
    if layout.columns == viewport_columns {
        return center();
    }
    Step::Again(Layout { stage: Stage::Fallback, columns: viewport_columns, viewport_columns, ..layout })
}
