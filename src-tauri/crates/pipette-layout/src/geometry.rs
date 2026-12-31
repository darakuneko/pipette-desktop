// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the keyboard drawing puts each key, in pixels. `scale` multiplies
//! [`KEY_UNIT`]. Shapes are in the key's own unrotated coordinates; rotate
//! them by [`key_rotation`].

use crate::filter::has_secondary_rect;
use crate::js;
use crate::matrix_wires::{MatrixWiresLayout, col_label_pitch, row_label_pitch};
use crate::rect_union::{PathSegment, Point, Rect, compute_union_path, path_contains, polygon_to_path};
use crate::rotate::rotate_point;
use crate::types::KleKey;

pub const KEY_SIZE_RATIO: f64 = 3.2;
pub const KEY_SPACING_RATIO: f64 = 0.2;
pub const KEY_ROUNDNESS: f64 = 0.08;
/// Pixels per 1u grid cell.
pub const KEY_UNIT: f64 = 54.0;
/// The gap between grid cells, vial-gui's spacing to size ratio.
pub const KEY_SPACING: f64 = KEY_UNIT * KEY_SPACING_RATIO / (KEY_SIZE_RATIO + KEY_SPACING_RATIO);
/// vial-gui's `SHADOW_SIDE_PADDING`.
const SHADOW_SIDE_PADDING: f64 = 0.1;
/// The inset of the drawn key face inside its grid cell.
pub const KEY_FACE_INSET: f64 = KEY_UNIT * SHADOW_SIDE_PADDING / (KEY_SIZE_RATIO + KEY_SPACING_RATIO);
/// The padding around the keyboard.
pub const KEYBOARD_PADDING: f64 = 5.0;

/// The label font size of every legend on the keyboard, 8 to 12px.
pub fn key_label_font_size(scale: f64) -> f64 {
    js::max(8.0, js::min(12.0, 12.0 * scale))
}

/// The key's grid cell without the spacing: the origin of its rotation and
/// label geometry.
fn grid_rect(key: &KleKey, scale: f64) -> Rect {
    let s = KEY_UNIT * scale;
    let spacing = KEY_SPACING * scale;
    Rect { x: s * key.x, y: s * key.y, w: s * key.width - spacing, h: s * key.height - spacing }
}

/// The inset face rectangle of a key's main rectangle. Labels and the inner
/// rectangle of a tap/hold key are placed in it, also for stepped/ISO keys.
pub fn key_face_rect(key: &KleKey, scale: f64) -> Rect {
    let inset = KEY_FACE_INSET * scale;
    let g = grid_rect(key, scale);
    Rect { x: g.x + inset, y: g.y + inset, w: g.w - 2.0 * inset, h: g.h - 2.0 * inset }
}

/// The corners of both rectangles of a key after rotation, for bounding
/// boxes. `s` is the pixels per unit and `spacing` the cell gap.
pub fn key_corners(key: &KleKey, s: f64, spacing: f64) -> Vec<Point> {
    let x0 = s * key.x;
    let y0 = s * key.y;
    let x1 = s * (key.x + key.width) - spacing;
    let y1 = s * (key.y + key.height) - spacing;
    let mut corners = vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    if has_secondary_rect(key) {
        let sx0 = x0 + s * key.x2;
        let sy0 = y0 + s * key.y2;
        let sx1 = s * (key.x + key.x2 + key.width2) - spacing;
        let sy1 = s * (key.y + key.y2 + key.height2) - spacing;
        corners.extend([(sx0, sy0), (sx1, sy0), (sx1, sy1), (sx0, sy1)]);
    }
    if key.rotation != 0.0 {
        let (cx, cy) = (s * key.rotation_x, s * key.rotation_y);
        for corner in &mut corners {
            *corner = rotate_point(corner.0, corner.1, key.rotation, cx, cy);
        }
    }
    corners
}

/// The rotated center of the key's main rectangle.
pub fn key_center(key: &KleKey, scale: f64) -> Point {
    let s = KEY_UNIT * scale;
    let spacing = KEY_SPACING * scale;
    let cx = s * (key.x + key.width / 2.0) - spacing / 2.0;
    let cy = s * (key.y + key.height / 2.0) - spacing / 2.0;
    if key.rotation == 0.0 {
        return (cx, cy);
    }
    rotate_point(cx, cy, key.rotation, s * key.rotation_x, s * key.rotation_y)
}

/// A clockwise rotation of `degrees` around (`cx`, `cy`) in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rotation {
    pub degrees: f64,
    pub cx: f64,
    pub cy: f64,
}

impl Rotation {
    /// Where a point of the key's own coordinates is drawn.
    pub fn apply(self, (x, y): Point) -> Point {
        rotate_point(x, y, self.degrees, self.cx, self.cy)
    }

    /// The point of the key's own coordinates drawn at `point`.
    pub fn apply_inverse(self, (x, y): Point) -> Point {
        rotate_point(x, y, -self.degrees, self.cx, self.cy)
    }
}

/// The rotation of a key or encoder; `None` for an unrotated one.
pub fn key_rotation(key: &KleKey, scale: f64) -> Option<Rotation> {
    let s = KEY_UNIT * scale;
    (key.rotation != 0.0).then_some(Rotation {
        degrees: key.rotation,
        cx: s * key.rotation_x,
        cy: s * key.rotation_y,
    })
}

/// The outline of a key's face.
#[derive(Debug, Clone, PartialEq)]
pub enum FaceShape {
    /// The union of a stepped/ISO key's two rectangles.
    Path(Vec<PathSegment>),
    /// A rounded rectangle.
    Rect { rect: Rect, corner: f64 },
}

impl FaceShape {
    /// The outline to draw, for either kind. A rectangle without a positive
    /// width and height has none.
    pub fn outline(&self) -> Vec<PathSegment> {
        match self {
            Self::Path(path) => path.clone(),
            Self::Rect { rect: Rect { x, y, w, h }, corner } => {
                if !(*w > 0.0 && *h > 0.0) {
                    return Vec::new();
                }
                let (x, y, right, bottom) = (*x, *y, x + w, y + h);
                polygon_to_path(&[(x, y), (right, y), (right, bottom), (x, bottom)], *corner)
            }
        }
    }

    /// Whether `point`, in the key's own coordinates, is on the face.
    pub fn contains(&self, point: Point) -> bool {
        path_contains(&self.outline(), point)
    }
}

/// The face of a key. A stepped key whose rectangles do not overlap is drawn
/// as its main rectangle.
pub fn key_face_shape(key: &KleKey, scale: f64) -> FaceShape {
    let s = KEY_UNIT * scale;
    let spacing = KEY_SPACING * scale;
    let corner = s * KEY_ROUNDNESS;
    if has_secondary_rect(key) {
        let main = grid_rect(key, scale);
        let second = Rect {
            x: main.x + s * key.x2,
            y: main.y + s * key.y2,
            w: s * key.width2 - spacing,
            h: s * key.height2 - spacing,
        };
        let path = compute_union_path(main, second, corner, KEY_FACE_INSET * scale);
        if !path.is_empty() {
            return FaceShape::Path(path);
        }
    }
    FaceShape::Rect { rect: key_face_rect(key, scale), corner }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
}

/// The circle of an encoder direction.
pub fn encoder_face_shape(key: &KleKey, scale: f64) -> Circle {
    let g = grid_rect(key, scale);
    Circle { cx: g.x + g.w / 2.0, cy: g.y + g.h / 2.0, r: js::min(g.w, g.h) / 2.0 }
}

/// The thickness of the matrix wire label bands left of and above the keys.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Gutter {
    pub left: f64,
    pub top: f64,
}

/// The gutters the wire labels need: zero without the overlay, otherwise room
/// for each axis's label lines and at least half a key.
pub fn matrix_gutter(wires: Option<&MatrixWiresLayout>, scale: f64) -> Gutter {
    let Some(wires) = wires else {
        return Gutter::default();
    };
    let font_size = key_label_font_size(scale);
    let band = |lines: usize, pitch: f64| js::max(KEY_UNIT * 0.5 * scale, lines as f64 * pitch + font_size);
    Gutter {
        left: band(wires.row_line_count, row_label_pitch(font_size)),
        top: band(wires.col_line_count, col_label_pitch(font_size)),
    }
}

/// The drawing's size and the coordinate of its top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub width: f64,
    pub height: f64,
    pub origin_x: f64,
    pub origin_y: f64,
}

/// The bounds of the visible keys with their padding. A gutter is added on
/// both sides of its axis, so the keyboard stays centered.
pub fn keyboard_bounds(visible_keys: &[KleKey], scale: f64, gutter: Gutter) -> Bounds {
    let pad_x = KEYBOARD_PADDING + gutter.left;
    let pad_y = KEYBOARD_PADDING + gutter.top;
    if visible_keys.is_empty() {
        return Bounds { width: pad_x * 2.0, height: pad_y * 2.0, origin_x: -pad_x, origin_y: -pad_y };
    }
    let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
    let (mut max_x, mut max_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let s = KEY_UNIT * scale;
    let spacing = KEY_SPACING * scale;
    for key in visible_keys {
        for (x, y) in key_corners(key, s, spacing) {
            if x < min_x {
                min_x = x;
            }
            if y < min_y {
                min_y = y;
            }
            if x > max_x {
                max_x = x;
            }
            if y > max_y {
                max_y = y;
            }
        }
    }
    Bounds {
        width: max_x - min_x + pad_x * 2.0,
        height: max_y - min_y + pad_y * 2.0,
        origin_x: min_x - pad_x,
        origin_y: min_y - pad_y,
    }
}
