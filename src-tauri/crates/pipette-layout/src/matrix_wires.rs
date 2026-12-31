// SPDX-License-Identifier: GPL-2.0-or-later
//! The matrix wiring overlay: one polyline per matrix row and column through
//! the key centers, a node on each key, and the row/column numbers in a
//! gutter left of and above the keyboard, stacked in lines where they would
//! overlap.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ergonomics::cluster_rows_by_y;
use crate::geometry::key_center;
use crate::js;
use crate::rect_union::Point;
use crate::types::{KleKey, MatrixPos};

/// A wire number's place: `across` is the coordinate along the gutter (y for a
/// row, x for a column) and `line` the stacked gutter line, from 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatrixWireLabel {
    pub across: f64,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatrixWire {
    /// The matrix row or column.
    pub index: u32,
    /// Drawn as a polyline when there are at least two.
    pub points: Vec<Point>,
    /// One for a row; one per top-row key for a column, sorted by `across`.
    pub labels: Vec<MatrixWireLabel>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatrixNode {
    /// The key's physical switch.
    pub pos: MatrixPos,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MatrixWiresLayout {
    pub rows: Vec<MatrixWire>,
    pub cols: Vec<MatrixWire>,
    pub nodes: Vec<MatrixNode>,
    /// The label lines the row gutter needs.
    pub row_line_count: usize,
    /// The label lines the column gutter needs.
    pub col_line_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Row,
    Col,
}

/// The distance between row number lines, which sit side by side.
pub fn row_label_pitch(font_size: f64) -> f64 {
    font_size * 1.4
}

/// The distance between column number lines, which sit on top of each other.
pub fn col_label_pitch(font_size: f64) -> f64 {
    font_size
}

/// The width of the wires at `scale`.
pub fn wire_stroke_width(scale: f64) -> f64 {
    js::max(0.75, scale)
}

/// The radius of a key's node at `scale`.
pub fn wire_node_radius(scale: f64) -> f64 {
    js::max(2.0, 2.5 * scale)
}

struct PlacedKey {
    pos: MatrixPos,
    /// The switch the key is wired as.
    effective: MatrixPos,
    x: f64,
    y: f64,
}

/// Keys grouped by wire index, ascending.
fn group_and_order(placed: &[PlacedKey], axis: Axis) -> Vec<(u32, Vec<&PlacedKey>)> {
    let group_by = |p: &PlacedKey| if axis == Axis::Row { p.effective.row } else { p.effective.col };
    let order_by = |p: &PlacedKey| if axis == Axis::Row { p.effective.col } else { p.effective.row };
    let along = |p: &PlacedKey| if axis == Axis::Row { p.x } else { p.y };

    let mut groups: BTreeMap<u32, Vec<&PlacedKey>> = BTreeMap::new();
    for p in placed {
        groups.entry(group_by(p)).or_default().push(p);
    }
    for members in groups.values_mut() {
        members.sort_by(|a, b| {
            order_by(a)
                .cmp(&order_by(b))
                .then_with(|| js::compare(along(a), along(b)))
                // By the text of the position, so (10, 0) is before (2, 0).
                .then_with(|| compare_utf16(&a.pos.pos_key(), &b.pos.pos_key()))
        });
    }
    groups.into_iter().collect()
}

/// The order of JavaScript's `<` on strings.
fn compare_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Gives each label, in wire order, a line past every earlier label closer
/// than `pitch`, so a lower index always takes the lower line.
fn assign_label_lines(positions: &[f64], pitch: f64) -> (Vec<usize>, usize) {
    let mut lines = vec![0usize; positions.len()];
    let mut count = 0;
    for i in 0..positions.len() {
        let line = (0..i)
            .filter(|&j| (positions[i] - positions[j]).abs() < pitch)
            .map(|j| lines[j] + 1)
            .max()
            .unwrap_or(0);
        lines[i] = line;
        count = count.max(line + 1);
    }
    (lines, count)
}

fn build_axis_wires(
    placed: &[PlacedKey],
    axis: Axis,
    font_size: f64,
    extra_anchors: &HashSet<MatrixPos>,
) -> (Vec<MatrixWire>, usize) {
    let along = |p: &PlacedKey| if axis == Axis::Row { p.x } else { p.y };
    let across = |p: &PlacedKey| if axis == Axis::Row { p.y } else { p.x };
    let pitch = match axis {
        Axis::Row => row_label_pitch(font_size),
        Axis::Col => col_label_pitch(font_size),
    };
    let groups = group_and_order(placed, axis);

    // Each wire's label positions: the member nearest the gutter, then the
    // extra anchors, dropping any within the pitch of one already kept.
    let kept: Vec<Vec<f64>> = groups
        .iter()
        .map(|(_, members)| {
            let anchor = members.iter().copied().reduce(|min, p| if along(p) < along(min) { p } else { min });
            let mut extra: Vec<&PlacedKey> =
                members.iter().copied().filter(|p| extra_anchors.contains(&p.pos)).collect();
            extra.sort_by(|a, b| js::compare(across(a), across(b)));
            let mut kept: Vec<f64> = Vec::new();
            for candidate in anchor.into_iter().chain(extra) {
                let value = across(candidate);
                if !kept.iter().any(|k| (k - value).abs() < pitch) {
                    kept.push(value);
                }
            }
            kept.sort_by(|&a, &b| js::compare(a, b));
            kept
        })
        .collect();

    let flat: Vec<f64> = kept.iter().flatten().copied().collect();
    let (lines, count) = assign_label_lines(&flat, pitch);
    let mut lines = lines.into_iter();

    let wires = groups
        .iter()
        .zip(kept)
        .map(|((index, members), kept)| MatrixWire {
            index: *index,
            points: members.iter().map(|p| (p.x, p.y)).collect(),
            labels: kept
                .into_iter()
                .zip(lines.by_ref())
                .map(|(across, line)| MatrixWireLabel { across, line })
                .collect(),
        })
        .collect();
    (wires, count)
}

/// Builds the overlay of the visible keys. `cells` overrides the switch a key
/// is wired as, by its physical switch; `font_size` is the label font size.
/// Decals, encoders, keys without a switch and repeated switches are left
/// out.
pub fn build_matrix_wires(
    visible_keys: &[KleKey],
    cells: &HashMap<MatrixPos, MatrixPos>,
    scale: f64,
    font_size: f64,
) -> MatrixWiresLayout {
    let mut seen = HashSet::new();
    let mut placed = Vec::new();
    let mut wired = Vec::new();

    for key in visible_keys {
        if key.decal {
            continue;
        }
        let Some(pos) = key.matrix_pos() else { continue };
        if !seen.insert(pos) {
            continue;
        }
        wired.push(key.clone());
        let (x, y) = key_center(key, scale);
        let effective = cells.get(&pos).copied().unwrap_or(pos);
        placed.push(PlacedKey { pos, effective, x, y });
    }

    // The keys of the physical top row, from the unrotated grid: they get a
    // column number above them.
    let top_row: HashSet<MatrixPos> =
        cluster_rows_by_y(&wired).first().into_iter().flatten().filter_map(KleKey::matrix_pos).collect();
    let (rows, row_line_count) = build_axis_wires(&placed, Axis::Row, font_size, &HashSet::new());
    let (cols, col_line_count) = build_axis_wires(&placed, Axis::Col, font_size, &top_row);

    let nodes = placed.into_iter().map(|p| MatrixNode { pos: p.pos, x: p.x, y: p.y }).collect();
    MatrixWiresLayout { rows, cols, nodes, row_line_count, col_line_count }
}

/// Where a wire number is drawn: its line stack is centered in the gutter
/// band, which starts at the drawing's origin.
pub fn wire_label_point(
    label: MatrixWireLabel,
    axis: Axis,
    layout: &MatrixWiresLayout,
    origin: Point,
    band: f64,
    font_size: f64,
) -> Point {
    let (start, count, pitch) = match axis {
        Axis::Row => (origin.0, layout.row_line_count, row_label_pitch(font_size)),
        Axis::Col => (origin.1, layout.col_line_count, col_label_pitch(font_size)),
    };
    let across_band = start + band / 2.0 + (label.line as f64 - (count as f64 - 1.0) / 2.0) * pitch;
    match axis {
        Axis::Row => (across_band, label.across),
        Axis::Col => (label.across, across_band),
    }
}
