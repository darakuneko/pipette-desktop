// SPDX-License-Identifier: GPL-2.0-or-later
//! A grid of coloured cells with names beside its rows and over its columns,
//! such as the activity of each weekday and hour.

use std::sync::Arc;

use gpui_kit::{
    App, Bounds, Entity, HitboxBehavior, InteractiveElement as _, IntoElement, MouseMoveEvent,
    ParentElement as _, SharedString, Styled as _, TestSupportExt as _, Window, canvas, div, fill, px, size,
};
use pipette_analyze::color::{CHART_TICK_FONT_SIZE, Color};

use super::TooltipFor;
use super::paint::{Frame, text};
use super::resolve;
use super::tip::{ChartTip, Hover};
use crate::metrics::{REM_PX, rem};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The room of the row names and of the column names.
const ROW_NAMES: f32 = 40.;
const COLUMN_NAMES: f32 = 16.;
/// The space between cells and their corner radius.
const GAP: f32 = 2.;
const CORNER: f32 = 2.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeatCell {
    pub color: Color,
    pub opacity: f32,
}

pub struct HeatGridData {
    pub columns: usize,
    /// Row by row; `None` leaves a cell out.
    pub cells: Vec<Option<HeatCell>>,
    pub row_names: Vec<SharedString>,
    /// One per column; an empty one is not drawn.
    pub column_names: Vec<SharedString>,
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
        (
            ((width - ROW_NAMES) / self.columns.max(1) as f32).max(1.),
            ((height - COLUMN_NAMES) / self.rows().max(1) as f32).max(1.),
        )
    }

    /// The index of the cell at `x`, `y` of a grid `width` by `height`.
    pub fn cell_at(&self, (width, height): (f32, f32), x: f32, y: f32) -> Option<usize> {
        let (across, down) = self.pitch(width, height);
        if x < ROW_NAMES || y < COLUMN_NAMES {
            return None;
        }
        let column = ((x - ROW_NAMES) / across) as usize;
        let row = ((y - COLUMN_NAMES) / down) as usize;
        let index = row * self.columns + column;
        (column < self.columns && self.cells.get(index).is_some_and(Option::is_some)).then_some(index)
    }
}

fn paint(data: &HeatGridData, (width, height): (f32, f32), frame: Frame, window: &mut Window, cx: &mut App) {
    let muted = cx.palette().content_muted;
    let (across, down) = data.pitch(width, height);
    let font = CHART_TICK_FONT_SIZE;
    for (column, name) in data.column_names.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
        let x = ROW_NAMES + across * (column as f32 + 0.5);
        text(name, (x, COLUMN_NAMES / 2.), 0.5, font, muted, width, frame, window, cx);
    }
    for (row, name) in data.row_names.iter().enumerate() {
        let y = COLUMN_NAMES + down * (row as f32 + 0.5);
        text(name, (ROW_NAMES - 6., y), 1., font, muted, width, frame, window, cx);
    }
    for (index, cell) in data.cells.iter().enumerate() {
        let Some(cell) = cell else { continue };
        let (row, column) = (index / data.columns.max(1), index % data.columns.max(1));
        let bounds: Bounds<_> = Bounds::new(
            frame.at(ROW_NAMES + across * column as f32, COLUMN_NAMES + down * row as f32),
            size(px((across - GAP).max(1.) * frame.zoom), px((down - GAP).max(1.) * frame.zoom)),
        );
        let color = with_alpha(resolve(cell.color, cx), cell.opacity);
        window.paint_quad(fill(bounds, color).corner_radii(px(CORNER * frame.zoom)));
    }
}

/// The grid `data`, `height` design pixels high. `id` names it; its tooltip
/// goes to `tip`.
pub fn heat_grid(
    id: SharedString,
    data: &Arc<HeatGridData>,
    height: f32,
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
                    tip.update(cx, |tip, cx| tip.show(hover, cx));
                }
            });
        },
    )
    .size_full();
    div().id(id).test_support().w_full().h(rem(height)).flex_shrink_0().child(grid)
}

#[cfg(test)]
mod tests {
    use pipette_analyze::chart::Tooltip;
    use pipette_analyze::color::Token;

    use super::*;

    #[test]
    fn the_pointer_finds_the_cell_under_it() {
        let cell = Some(HeatCell { color: Color::Token(Token::Accent), opacity: 1. });
        let data = HeatGridData {
            columns: 2,
            cells: vec![cell, cell, None, cell],
            row_names: Vec::new(),
            column_names: Vec::new(),
            tooltip: Arc::new(|_| Tooltip::default()),
        };
        let size = (ROW_NAMES + 40., COLUMN_NAMES + 40.);
        let at = |x: f32, y: f32| data.cell_at(size, ROW_NAMES + x, COLUMN_NAMES + y);
        assert_eq!([at(1., 1.), at(21., 1.), at(1., 21.), at(21., 21.)], [Some(0), Some(1), None, Some(3)]);
        assert_eq!(data.cell_at(size, 1., 1.), None);
    }
}
