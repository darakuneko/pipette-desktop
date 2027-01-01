// SPDX-License-Identifier: GPL-2.0-or-later
//! What the exports share: the page's measures, the shape of a key and of an
//! encoder, and the texts the standard fonts can write.

use pipette_layout::rect_union::{Point, Rect, compute_union_polygon, inset_axis_aligned_polygon};
use pipette_layout::{KleKey, has_secondary_rect, rotate_point};

use super::canvas::{Canvas, Step, Style};

pub(super) const SPACING: f64 = 0.2 / 3.4;
pub(super) const FACE_INSET: f64 = 0.1 / 3.4;
pub(super) const ROUNDNESS: f64 = 0.08;
/// The control points of a quarter circle (the drawing of a key's outline).
const KAPPA: f64 = 0.552_284_749_8;

/// Millimetres.
pub(super) const PAGE_WIDTH: f64 = 297.;
pub(super) const MARGIN: f64 = 5.;
pub(super) const USABLE_WIDTH: f64 = PAGE_WIDTH - MARGIN * 2.;
pub(super) const FOOTER_HEIGHT: f64 = 6.;
pub(super) const BORDER_PAD: f64 = 4.;

/// `text` without what WinAnsi's Helvetica cannot write: everything outside
/// U+0020 to U+00FF.
pub(super) fn sanitize(text: &str) -> String {
    text.chars().filter(|&c| (' '..='\u{ff}').contains(&c)).collect()
}

/// A sanitized text without the spaces at its ends, no-break ones too.
pub(super) fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\u{a0}'])
}

/// The line under every page.
pub(super) fn footer_text(device_name: &str, stamp: &str) -> String {
    let name = sanitize(device_name);
    match trim(&name) {
        "" => format!("Exported {stamp} by Pipette"),
        name => format!("{name} - Exported {stamp} by Pipette"),
    }
}

/// Where the keys are on the page: their origin and the size of a unit, in
/// millimetres.
#[derive(Clone, Copy, Debug)]
pub(super) struct Placing {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) scale: f64,
}

/// The box around the keys, in units.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Bounds {
    pub(super) min_x: f64,
    pub(super) min_y: f64,
    pub(super) width: f64,
    pub(super) height: f64,
}

fn corners(key: &KleKey) -> Vec<Point> {
    let rect = |x: f64, y: f64, w: f64, h: f64| [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    let mut corners = rect(key.x, key.y, key.width, key.height).to_vec();
    if has_secondary_rect(key) {
        corners.extend(rect(key.x + key.x2, key.y + key.y2, key.width2, key.height2));
    }
    if key.rotation != 0. {
        for corner in &mut corners {
            *corner = rotate_point(corner.0, corner.1, key.rotation, key.rotation_x, key.rotation_y);
        }
    }
    corners
}

pub(super) fn bounds(keys: &[KleKey]) -> Bounds {
    let mut points = keys.iter().flat_map(corners);
    let Some(first) = points.next() else { return Bounds::default() };
    let (mut min, mut max) = (first, first);
    for (x, y) in points {
        min = (min.0.min(x), min.1.min(y));
        max = (max.0.max(x), max.1.max(y));
    }
    Bounds { min_x: min.0, min_y: min.1, width: max.0 - min.0, height: max.1 - min.1 }
}

/// Runs `draw` turned as `key` is.
pub(super) fn turned(canvas: &mut Canvas, key: &KleKey, at: Placing, draw: impl FnOnce(&mut Canvas)) {
    let turned = key.rotation != 0.;
    if turned {
        canvas.save();
        canvas.rotate(key.rotation, at.x + key.rotation_x * at.scale, at.y + key.rotation_y * at.scale);
    }
    draw(canvas);
    if turned {
        canvas.restore();
    }
}

/// A key's face: the rectangle inset in its cell, in millimetres.
#[derive(Clone, Copy, Debug)]
pub(super) struct Face {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) w: f64,
    pub(super) h: f64,
}

/// A polygon with its convex corners rounded, filled and stroked.
fn rounded_polygon(canvas: &mut Canvas, vertices: &[Point], radius: f64) {
    let n = vertices.len();
    if n < 3 {
        return;
    }
    /// The rounding of one corner: from `start` to `end`, the edges' unit
    /// directions into and out of it.
    struct Corner {
        start: Point,
        end: Point,
        radius: f64,
        into: Point,
        out: Point,
    }
    let corners: Vec<Corner> = (0..n)
        .map(|i| {
            let (prev, curr, next) = (vertices[(i + n - 1) % n], vertices[i], vertices[(i + 1) % n]);
            let (dx1, dy1) = (curr.0 - prev.0, curr.1 - prev.1);
            let (dx2, dy2) = (next.0 - curr.0, next.1 - curr.1);
            let (len1, len2) = (dx1.hypot(dy1), dx2.hypot(dy2));
            // A right turn, clockwise on the page, is a convex corner.
            let convex = dx1 * dy2 - dy1 * dx2 > 0.;
            let rounding = if convex { radius.min(len1.min(len2) / 2.) } else { 0. };
            let (into, out) = ((dx1 / len1, dy1 / len1), (dx2 / len2, dy2 / len2));
            if rounding <= 0. {
                return Corner { start: curr, end: curr, radius: 0., into, out };
            }
            let start = (curr.0 - into.0 * rounding, curr.1 - into.1 * rounding);
            let end = (curr.0 + out.0 * rounding, curr.1 + out.1 * rounding);
            Corner { start, end, radius: rounding, into, out }
        })
        .collect();
    let first = corners[0].end;
    let mut pen = first;
    let mut steps = Vec::new();
    for i in 1..=n {
        let corner = &corners[i % n];
        steps.push(Step::Line(corner.start.0 - pen.0, corner.start.1 - pen.1));
        pen = corner.start;
        if corner.radius > 0. {
            let handle = KAPPA * corner.radius;
            let c1 = (corner.start.0 + handle * corner.into.0, corner.start.1 + handle * corner.into.1);
            let c2 = (corner.end.0 - handle * corner.out.0, corner.end.1 - handle * corner.out.1);
            steps.push(Step::Curve([
                c1.0 - pen.0,
                c1.1 - pen.1,
                c2.0 - pen.0,
                c2.1 - pen.1,
                corner.end.0 - pen.0,
                corner.end.1 - pen.1,
            ]));
            pen = corner.end;
        }
    }
    canvas.path(&steps, first.0, first.1, Style::FillStroke);
}

/// Draws the outline of `key` in white with a black edge, and gives its face.
pub(super) fn key_shape(canvas: &mut Canvas, key: &KleKey, at: Placing) -> Face {
    let spacing = at.scale * SPACING;
    let inset = at.scale * FACE_INSET;
    let corner = at.scale * ROUNDNESS;
    // The cell, before the face's inset.
    let (gx, gy) = (at.x + key.x * at.scale, at.y + key.y * at.scale);
    let (gw, gh) = (key.width * at.scale - spacing, key.height * at.scale - spacing);
    let face = Face { x: gx + inset, y: gy + inset, w: gw - 2. * inset, h: gh - 2. * inset };
    canvas.set_draw_gray(0);
    canvas.set_fill_gray(255);
    let union = if has_secondary_rect(key) {
        let second = Rect {
            x: gx + key.x2 * at.scale,
            y: gy + key.y2 * at.scale,
            w: key.width2 * at.scale - spacing,
            h: key.height2 * at.scale - spacing,
        };
        compute_union_polygon(Rect { x: gx, y: gy, w: gw, h: gh }, second)
    } else {
        Vec::new()
    };
    if union.is_empty() {
        canvas.rounded_rect(face.x, face.y, face.w, face.h, corner, Style::FillStroke);
    } else {
        rounded_polygon(canvas, &inset_axis_aligned_polygon(&union, inset), corner);
    }
    face
}

/// Draws the circle of an encoder's key, and gives its centre and radius.
pub(super) fn encoder_shape(canvas: &mut Canvas, key: &KleKey, at: Placing) -> (f64, f64, f64) {
    let spacing = at.scale * SPACING;
    let cx = at.x + key.x * at.scale + (key.width * at.scale - spacing) / 2.;
    let cy = at.y + key.y * at.scale + (key.height * at.scale - spacing) / 2.;
    let r = key.width.min(key.height) * at.scale / 2. - spacing / 2.;
    canvas.set_draw_gray(0);
    canvas.set_fill_gray(255);
    canvas.circle(cx, cy, r, Style::FillStroke);
    (cx, cy, r)
}

/// The border drawn around a keyboard of `bounds` at `scale`, whose top is at
/// `y`: draws it and gives where the keys go.
pub(super) fn bordered(canvas: &mut Canvas, bounds: Bounds, scale: f64, y: f64) -> (Placing, f64, f64) {
    let spacing = scale * SPACING;
    let width = bounds.width * scale - spacing + BORDER_PAD * 2.;
    let height = bounds.height * scale - spacing + BORDER_PAD * 2.;
    let x = (PAGE_WIDTH - width) / 2.;
    canvas.set_draw_gray(180);
    canvas.set_line_width(0.3);
    canvas.rounded_rect(x, y, width, height, 1.5, Style::Stroke);
    let at =
        Placing { x: x + BORDER_PAD - bounds.min_x * scale, y: y + BORDER_PAD - bounds.min_y * scale, scale };
    (at, x, height)
}
