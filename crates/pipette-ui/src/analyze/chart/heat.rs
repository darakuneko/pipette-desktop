// SPDX-License-Identifier: GPL-2.0-or-later
//! A grid of coloured cells with names beside its rows and over its columns,
//! such as the activity of each weekday and hour.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{
    App, Bounds, Entity, HitboxBehavior, InteractiveElement as _, IntoElement, MouseMoveEvent,
    ParentElement as _, Rgba, SharedString, Styled as _, TestSupportExt as _, Window, canvas, div, fill,
    hsla, px, size,
};
use pipette_analyze::color::{CHART_TICK_FONT_SIZE, Color};

use super::TooltipFor;
use super::paint::{Frame, text};
use super::resolve;
use super::tip::{ChartTip, Hover};
use crate::metrics::{REM_PX, TOOLTIP_DELAY_MS, rem};
use crate::theme::{ActivePalette as _, color::with_alpha};

const CORNER: f32 = 2.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeatCell {
    pub color: Color,
    pub opacity: f32,
    /// Below 1 greys a cell out.
    pub saturation: f32,
}

/// The room for names and between cells, in design pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeatShape {
    pub row_names: f32,
    pub column_names: f32,
    pub gap: f32,
    /// Cells as high as they are wide.
    pub square: bool,
    /// Column names at the left edge of their column, not over its middle.
    pub names_left: bool,
}

pub struct HeatGridData {
    pub columns: usize,
    /// Row by row; `None` leaves a cell out.
    pub cells: Vec<Option<HeatCell>>,
    pub row_names: Vec<SharedString>,
    /// One per column; an empty one is not drawn.
    pub column_names: Vec<SharedString>,
    pub shape: HeatShape,
    /// The tooltip of the cell at an index of `cells`.
    pub tooltip: TooltipFor,
}

impl HeatGridData {
    pub fn rows(&self) -> usize {
        self.cells.len().div_ceil(self.columns.max(1))
    }

    /// The width and height of a cell, its gap included, in a grid `width` by
    /// `height`.
    fn pitch(&self, width: f32, height: f32) -> (f32, f32) {
        let across = ((width - self.shape.row_names) / self.columns.max(1) as f32).max(1.);
        let down = ((height - self.shape.column_names) / self.rows().max(1) as f32).max(1.);
        if self.shape.square {
            let side = across.min(down);
            (side, side)
        } else {
            (across, down)
        }
    }

    /// The width over the height of a grid of square cells that is `width`
    /// wide.
    pub fn ratio(&self, width: f32) -> f32 {
        let side = (width - self.shape.row_names) / self.columns.max(1) as f32;
        width / (self.shape.column_names + side * self.rows() as f32)
    }

    /// The index of the cell at `x`, `y` of a grid `width` by `height`.
    pub fn cell_at(&self, (width, height): (f32, f32), x: f32, y: f32) -> Option<usize> {
        let (across, down) = self.pitch(width, height);
        if x < self.shape.row_names || y < self.shape.column_names {
            return None;
        }
        let column = ((x - self.shape.row_names) / across) as usize;
        let row = ((y - self.shape.column_names) / down) as usize;
        let index = row * self.columns + column;
        (column < self.columns && self.cells.get(index).is_some_and(Option::is_some)).then_some(index)
    }
}

fn greyed(color: Rgba, saturation: f32) -> Rgba {
    if saturation >= 1. {
        return color;
    }
    let hsl = gpui_kit::Hsla::from(color);
    hsla(hsl.h, hsl.s * saturation, hsl.l, hsl.a).into()
}

fn paint(data: &HeatGridData, (width, height): (f32, f32), frame: Frame, window: &mut Window, cx: &mut App) {
    let muted = cx.palette().content_muted;
    let (across, down) = data.pitch(width, height);
    let font = CHART_TICK_FONT_SIZE;
    let shape = data.shape;
    for (column, name) in data.column_names.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
        let (at, align) = match shape.names_left {
            true => (column as f32, 0.),
            false => (column as f32 + 0.5, 0.5),
        };
        let x = shape.row_names + across * at;
        text(name, (x, shape.column_names / 2.), align, font, muted, width, frame, window, cx);
    }
    for (row, name) in data.row_names.iter().enumerate() {
        let y = shape.column_names + down * (row as f32 + 0.5);
        text(name, (shape.row_names - 6., y), 1., font, muted, width, frame, window, cx);
    }
    for (index, cell) in data.cells.iter().enumerate() {
        let Some(cell) = cell else { continue };
        if cell.opacity <= 0. {
            continue;
        }
        let (row, column) = (index / data.columns.max(1), index % data.columns.max(1));
        let bounds: Bounds<_> = Bounds::new(
            frame.at(shape.row_names + across * column as f32, shape.column_names + down * row as f32),
            size(px((across - shape.gap).max(1.) * frame.zoom), px((down - shape.gap).max(1.) * frame.zoom)),
        );
        let color = with_alpha(greyed(resolve(cell.color, cx), cell.saturation), cell.opacity);
        window.paint_quad(fill(bounds, color).corner_radii(px(CORNER * frame.zoom)));
    }
}

/// How high a grid is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeatHeight {
    /// Design pixels.
    Fixed(f32),
    /// As high as square cells make it at this width over height.
    Ratio(f32),
}

/// The grid `data`. `id` names it; its tooltip goes to `tip`.
pub fn heat_grid(
    id: SharedString,
    data: &Arc<HeatGridData>,
    height: HeatHeight,
    tip: &Entity<ChartTip>,
) -> impl IntoElement + use<> {
    let (drawn, tip, owner) = (Arc::clone(data), tip.clone(), id.clone());
    let grid = canvas(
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
                let (x, y) = frame.design(event.position);
                let cell = hitbox.is_hovered(window).then(|| data.cell_at(size, x, y)).flatten();
                let Some(cell) = cell else {
                    if tip.read(cx).is_owned_by(&owner) {
                        tip.update(cx, ChartTip::clear);
                    }
                    return;
                };
                if !tip.read(cx).is_at(&owner, cell) {
                    let hover = Hover {
                        owner: owner.clone(),
                        row: cell,
                        at: event.position,
                        tooltip: (data.tooltip)(cell),
                        dots: Vec::new(),
                        cursor: None,
                    };
                    let delay = Duration::from_millis(TOOLTIP_DELAY_MS);
                    tip.update(cx, |tip, cx| tip.show_after(hover, delay, cx));
                }
            });
        },
    )
    .size_full();
    let grid = div().id(id).test_support().w_full().flex_shrink_0().child(grid);
    match height {
        HeatHeight::Fixed(height) => grid.h(rem(height)),
        HeatHeight::Ratio(ratio) => {
            let mut grid = grid;
            grid.style().aspect_ratio = Some(ratio);
            grid
        }
    }
}

#[cfg(test)]
mod tests {
    use pipette_analyze::chart::Tooltip;
    use pipette_analyze::color::Token;

    use super::*;

    fn grid(shape: HeatShape) -> HeatGridData {
        let cell = Some(HeatCell { color: Color::Token(Token::Accent), opacity: 1., saturation: 1. });
        HeatGridData {
            columns: 2,
            cells: vec![cell, cell, None, cell],
            row_names: Vec::new(),
            column_names: Vec::new(),
            shape,
            tooltip: Arc::new(|_| Tooltip::default()),
        }
    }

    const SHAPE: HeatShape =
        HeatShape { row_names: 40., column_names: 16., gap: 2., square: false, names_left: false };

    #[test]
    fn the_pointer_finds_the_cell_under_it() {
        let data = grid(SHAPE);
        let size = (40. + 40., 16. + 40.);
        let at = |x: f32, y: f32| data.cell_at(size, 40. + x, 16. + y);
        assert_eq!([at(1., 1.), at(21., 1.), at(1., 21.), at(21., 21.)], [Some(0), Some(1), None, Some(3)]);
        assert_eq!(data.cell_at(size, 1., 1.), None);
    }

    #[test]
    fn square_cells_follow_the_narrower_side() {
        let data = grid(HeatShape { square: true, ..SHAPE });
        assert_eq!(data.ratio(240.), 240. / (16. + 200.));
        // Twice as wide as high: the cells are as the height allows.
        assert_eq!(data.cell_at((240., 56.), 61., 17.), Some(1));
    }
}
