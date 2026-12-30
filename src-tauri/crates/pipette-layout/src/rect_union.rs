// SPDX-License-Identifier: GPL-2.0-or-later
//! The outline of the union of two axis-aligned rectangles with rounded
//! corners, the shape of a stepped or ISO enter key (vial-gui uses
//! `QPainterPath.united()`).

use crate::js;

/// A point in screen coordinates (y down).
pub type Point = (f64, f64);

/// A rectangle by its top-left corner and size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// One step of an outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathSegment {
    MoveTo(Point),
    LineTo(Point),
    /// A clockwise quarter arc of `radius`, the shorter way round.
    ArcTo {
        radius: f64,
        to: Point,
    },
    Close,
}

/// Grid coordinates closer than this are the same: far above floating point
/// noise and far below a visible difference.
const GRID_SNAP_EPSILON: f64 = 1e-6;

// Directions: 0 = right, 1 = down, 2 = left, 3 = up.
const STEP: [(isize, isize); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
// For each direction from a grid vertex (col, row), the cell that must be
// filled (on the right of the edge) and the one that must be empty.
const INTERIOR_OFFSET: [(isize, isize); 4] = [(0, 0), (-1, 0), (-1, -1), (0, -1)];
const EXTERIOR_OFFSET: [(isize, isize); 4] = [(0, -1), (0, 0), (-1, 0), (-1, -1)];
// Right turn, straight, left turn, U-turn.
const TURN_ORDER: [usize; 4] = [1, 0, 3, 2];

/// The sorted grid lines, nearly equal ones merged into the earlier one.
fn grid_lines(edges: [f64; 4]) -> Vec<f64> {
    let mut sorted = edges.to_vec();
    sorted.sort_by(|&a, &b| js::compare(a, b));
    let mut lines: Vec<f64> = Vec::with_capacity(4);
    for value in sorted {
        match lines.last() {
            Some(&last) => {
                if value - last >= GRID_SNAP_EPSILON {
                    lines.push(value);
                }
            }
            None => lines.push(value),
        }
    }
    lines
}

/// The clockwise boundary of the union of `a` and `b`; empty when they do not
/// overlap.
pub fn compute_union_polygon(a: Rect, b: Rect) -> Vec<Point> {
    let (al, at, ar, ab) = (a.x, a.y, a.x + a.w, a.y + a.h);
    let (bl, bt, br, bb) = (b.x, b.y, b.x + b.w, b.y + b.h);
    if ar <= bl || br <= al || ab <= bt || bb <= at {
        return Vec::new();
    }

    let xs = grid_lines([al, ar, bl, br]);
    let ys = grid_lines([at, ab, bt, bb]);
    let cols = xs.len() as isize - 1;
    let rows = ys.len() as isize - 1;

    let filled = |c: isize, r: isize| -> bool {
        if c < 0 || c >= cols || r < 0 || r >= rows {
            return false;
        }
        let (c, r) = (c as usize, r as usize);
        let mx = (xs[c] + xs[c + 1]) / 2.0;
        let my = (ys[r] + ys[r + 1]) / 2.0;
        (mx > al && mx < ar && my > at && my < ab) || (mx > bl && mx < br && my > bt && my < bb)
    };

    // The topmost horizontal boundary going right.
    let start = (0..rows)
        .flat_map(|r| (0..cols).map(move |c| (c, r)))
        .find(|&(c, r)| filled(c, r) && !filled(c, r - 1));
    let Some((start_col, start_row)) = start else {
        return Vec::new();
    };

    let mut raw = Vec::new();
    let (mut col, mut row, mut dir) = (start_col, start_row, 0usize);
    loop {
        raw.push((xs[col as usize], ys[row as usize]));

        let next = TURN_ORDER.iter().map(|turn| (dir + turn) % 4).find(|&nd| {
            let (ic, ir) = INTERIOR_OFFSET[nd];
            let (ec, er) = EXTERIOR_OFFSET[nd];
            filled(col + ic, row + ir) && !filled(col + ec, row + er)
        });
        let Some(next) = next else { break };
        dir = next;
        col += STEP[next].0;
        row += STEP[next].1;

        if (col == start_col && row == start_row) || raw.len() >= ((cols + rows) * 4) as usize {
            break;
        }
    }

    remove_collinear(raw)
}

fn remove_collinear(vertices: Vec<Point>) -> Vec<Point> {
    let n = vertices.len();
    if n <= 3 {
        return vertices;
    }
    (0..n)
        .filter_map(|i| {
            let prev = vertices[(i + n - 1) % n];
            let curr = vertices[i];
            let next = vertices[(i + 1) % n];
            let cross = (curr.0 - prev.0) * (next.1 - curr.1) - (curr.1 - prev.1) * (next.0 - curr.0);
            (cross.abs() > 1e-10).then_some(curr)
        })
        .collect()
}

struct CornerArc {
    start: Point,
    end: Point,
    radius: f64,
}

/// The outline of a clockwise polygon, its convex corners rounded with
/// radius `r`. Empty for fewer than 3 vertices.
pub fn polygon_to_path(vertices: &[Point], r: f64) -> Vec<PathSegment> {
    let n = vertices.len();
    if n < 3 {
        return Vec::new();
    }

    let arcs: Vec<CornerArc> = (0..n)
        .map(|i| {
            let prev = vertices[(i + n - 1) % n];
            let curr = vertices[i];
            let next = vertices[(i + 1) % n];
            let (dx1, dy1) = (curr.0 - prev.0, curr.1 - prev.1);
            let len1 = dx1.hypot(dy1);
            let (dx2, dy2) = (next.0 - curr.0, next.1 - curr.1);
            let len2 = dx2.hypot(dy2);

            // A right turn is a convex corner in screen coordinates.
            let convex = dx1 * dy2 - dy1 * dx2 > 0.0;
            let max_radius = js::min(len1, len2) / 2.0;
            let radius = if convex { js::min(r, max_radius) } else { 0.0 };
            if radius <= 0.0 {
                return CornerArc { start: curr, end: curr, radius: 0.0 };
            }
            CornerArc {
                start: (curr.0 - (dx1 / len1) * radius, curr.1 - (dy1 / len1) * radius),
                end: (curr.0 + (dx2 / len2) * radius, curr.1 + (dy2 / len2) * radius),
                radius,
            }
        })
        .collect();

    let mut path = vec![PathSegment::MoveTo(arcs[0].end)];
    for arc in (1..=n).map(|i| &arcs[i % n]) {
        path.push(PathSegment::LineTo(arc.start));
        if arc.radius > 0.0 {
            path.push(PathSegment::ArcTo { radius: arc.radius, to: arc.end });
        }
    }
    path.push(PathSegment::Close);
    path
}

/// Whether `point` is inside an outline of axis-aligned lines and quarter
/// arcs, as [`polygon_to_path`] builds for such a polygon.
pub fn path_contains(path: &[PathSegment], point: Point) -> bool {
    let (px, py) = point;
    // The polygon with sharp corners, then the corners the arcs cut off.
    let mut vertices: Vec<Point> = Vec::new();
    let mut current = (0.0, 0.0);
    let mut cut_off = false;
    for segment in path {
        match *segment {
            PathSegment::MoveTo(to) | PathSegment::LineTo(to) => {
                vertices.push(to);
                current = to;
            }
            PathSegment::ArcTo { radius, to } => {
                let from: Point = current;
                // A clockwise arc has its center right of the chord.
                let right = (from.1 - to.1, to.0 - from.0);
                let (a, b) = ((from.0, to.1), (to.0, from.1));
                let a_is_center = (a.0 - from.0) * right.0 + (a.1 - from.1) * right.1 > 0.0;
                let (center, corner) = if a_is_center { (a, b) } else { (b, a) };
                vertices.extend([corner, to]);
                current = to;
                let between = |v: f64, x: f64, y: f64| v > x.min(y) && v < x.max(y);
                cut_off |= between(px, corner.0, center.0)
                    && between(py, corner.1, center.1)
                    && (px - center.0).hypot(py - center.1) > radius;
            }
            PathSegment::Close => {}
        }
    }

    // Even-odd ray casting to the right.
    let mut inside = false;
    let mut previous = vertices.last().copied().unwrap_or_default();
    for &(x, y) in &vertices {
        let (last_x, last_y) = previous;
        if (y > py) != (last_y > py) && px < (last_x - x) * (py - y) / (last_y - y) + x {
            inside = !inside;
        }
        previous = (x, y);
    }
    inside && !cut_off
}

/// The outline as SVG path data.
pub fn svg_path(path: &[PathSegment]) -> String {
    let n = js::number_to_string;
    path.iter()
        .map(|segment| match *segment {
            PathSegment::MoveTo((x, y)) => format!("M {} {}", n(x), n(y)),
            PathSegment::LineTo((x, y)) => format!("L {} {}", n(x), n(y)),
            PathSegment::ArcTo { radius, to: (x, y) } => {
                format!("A {} {} 0 0 1 {} {}", n(radius), n(radius), n(x), n(y))
            }
            PathSegment::Close => "Z".to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Shrinks a clockwise polygon whose corners are all right angles by `inset`.
pub fn inset_axis_aligned_polygon(vertices: &[Point], inset: f64) -> Vec<Point> {
    if inset == 0.0 {
        return vertices.to_vec();
    }
    let n = vertices.len();
    (0..n)
        .map(|i| {
            let prev = vertices[(i + n - 1) % n];
            let v = vertices[i];
            let next = vertices[(i + 1) % n];
            let dx_in = js::sign(v.0 - prev.0);
            let dy_in = js::sign(v.1 - prev.1);
            let dx_out = js::sign(next.0 - v.0);
            let dy_out = js::sign(next.1 - v.1);
            // The inward normal is (-dy, dx): each edge sets one offset.
            let (mut ox, mut oy) = (0.0, 0.0);
            if dx_in != 0.0 {
                oy = dx_in * inset;
            } else {
                ox = -dy_in * inset;
            }
            if dx_out != 0.0 {
                oy = dx_out * inset;
            } else {
                ox = -dy_out * inset;
            }
            (v.0 + ox, v.1 + oy)
        })
        .collect()
}

/// The rounded outline of the union of two overlapping rectangles, shrunk by
/// `inset`. Empty when they do not overlap.
pub fn compute_union_path(a: Rect, b: Rect, corner_radius: f64, inset: f64) -> Vec<PathSegment> {
    let vertices = compute_union_polygon(a, b);
    polygon_to_path(&inset_axis_aligned_polygon(&vertices, inset), corner_radius)
}
