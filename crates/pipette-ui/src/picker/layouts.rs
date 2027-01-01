// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboards the Basic tab draws. The layout data, ported from vial-gui's
//! `display_keyboard_defs.py`, is in display-keyboards.json.

use std::sync::LazyLock;

use pipette_js_json::Value;
use pipette_layout::{KleKey, parse_kle};

use super::categories::ViewType;

/// Grid cells per key unit, as in vial-gui.
const GRID_SCALE: f64 = 4.;
/// The distance between two grid cells: an 8px track and a 4px gap.
pub const CELL_PITCH: f64 = 12.;
pub const CELL_GAP: f64 = 4.;

/// The L shape of a stepped or ISO key, as corners in fractions of its
/// bounding box.
pub type Outline = [(f64, f64); 6];

/// One key of a display keyboard, in grid cells.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayKey {
    pub qmk_id: String,
    pub column: u32,
    pub row: u32,
    pub column_span: u32,
    pub row_span: u32,
    pub outline: Option<Outline>,
}

#[derive(Debug)]
pub struct DisplayLayout {
    pub id: String,
    /// The narrowest pane the layout is drawn in, in design pixels.
    pub min_width: f64,
    /// The keys, in the order of the layout.
    pub keys: Vec<DisplayKey>,
    /// Positions before the grid: the order multi-selection counts in.
    pub kle: Vec<KleKey>,
}

impl DisplayLayout {
    /// The size of the grid in cells.
    pub fn grid(&self) -> (u32, u32) {
        self.keys.iter().fold((0, 0), |(columns, rows), key| {
            (columns.max(key.column + key.column_span), rows.max(key.row + key.row_span))
        })
    }

    /// The distance between two columns of cells in a pane of `width` design
    /// pixels: [`CELL_PITCH`], or less where the keyboard would be wider than
    /// the pane, so that all of it shows.
    pub fn column_pitch(&self, width: f64) -> f64 {
        let (columns, _) = self.grid();
        CELL_PITCH.min((width + CELL_GAP) / f64::from(columns.max(1)))
    }
}

/// The key label: the keycode the key stands for.
pub(crate) fn key_id(key: &KleKey) -> Option<&str> {
    key.labels.first().and_then(|label| label.as_deref()).filter(|label| !label.is_empty())
}

/// The bounding box of a stepped key and its outline; `None` for a plain
/// rectangle.
fn stepped(key: &KleKey) -> Option<((f64, f64, f64, f64), Outline)> {
    let (w, h) = (key.width, key.height);
    let (x2, y2, w2, h2) = (key.x2, key.y2, key.width2, key.height2);
    if x2 == 0. && y2 == 0. && w2 == w && h2 == h {
        return None;
    }
    let left = 0f64.min(x2);
    let top = 0f64.min(y2);
    let width = w.max(x2 + w2) - left;
    let height = h.max(y2 + h2) - top;
    let px = -left / width;
    let prx = (-left + w) / width;
    let pby = (-top + h) / height;
    let sx = (x2 - left) / width;
    let srx = (x2 - left + w2) / width;
    let sby = (y2 - top + h2) / height;
    let outline = [(sx, 0.), (srx, 0.), (prx, pby), (px, pby), (px, sby), (sx, sby)];
    Some(((left, top, width, height), outline))
}

fn cells(units: f64) -> u32 {
    // Rounds halves up; the value is never negative here.
    (units * GRID_SCALE + 0.5).floor().max(0.) as u32
}

fn display_key(key: &KleKey) -> Option<DisplayKey> {
    let qmk_id = key_id(key)?.to_owned();
    let (offset, size, outline) = match stepped(key) {
        Some(((left, top, width, height), outline)) => ((left, top), (width, height), Some(outline)),
        None => ((0., 0.), (key.width, key.height), None),
    };
    Some(DisplayKey {
        qmk_id,
        column: cells(key.x + offset.0),
        row: cells(key.y + offset.1),
        column_span: cells(size.0),
        row_span: cells(size.1),
        outline,
    })
}

fn layout(value: &Value) -> Option<DisplayLayout> {
    let object = value.as_object()?;
    let rows = match object.get("kle")? {
        Value::Array(rows) => rows,
        _ => return None,
    };
    let kle = parse_kle(rows).ok()?.keys;
    let &Value::Number(min_width) = object.get("minWidth")? else { return None };
    Some(DisplayLayout {
        id: object.get("id")?.as_str()?.to_owned(),
        min_width,
        keys: kle.iter().filter_map(display_key).collect(),
        kle,
    })
}

/// The layouts by view type, the widest first.
static LAYOUTS: LazyLock<[Vec<DisplayLayout>; 3]> = LazyLock::new(|| {
    let data = pipette_js_json::parse(include_str!("display-keyboards.json")).ok();
    ["ansi", "iso", "jis"].map(|view| {
        let list = data.as_ref().and_then(Value::as_object).and_then(|data| data.get(view));
        match list {
            Some(Value::Array(layouts)) => layouts.iter().filter_map(layout).collect(),
            _ => Vec::new(),
        }
    })
});

/// The layouts of a view type, the widest first; none for the list view.
pub fn layouts(view: ViewType) -> &'static [DisplayLayout] {
    match view {
        ViewType::Ansi => &LAYOUTS[0],
        ViewType::Iso => &LAYOUTS[1],
        ViewType::Jis => &LAYOUTS[2],
        ViewType::List => &[],
    }
}

/// The widest layout that fits `width` design pixels.
pub fn layout_for_width(view: ViewType, width: f64) -> Option<&'static DisplayLayout> {
    layouts(view).iter().find(|layout| width >= layout.min_width)
}
