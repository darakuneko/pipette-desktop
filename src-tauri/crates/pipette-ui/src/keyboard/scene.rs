// SPDX-License-Identifier: GPL-2.0-or-later
//! The geometry of a whole keyboard in design pixels at its scale: what
//! follows from the keys, the legends, the scale and the wire overlay, and no
//! colour.

use std::collections::HashMap;
use std::sync::Arc;

use pipette_layout::geometry::{
    Bounds, KEY_FACE_INSET, KEY_ROUNDNESS, KEY_SPACING, KEY_UNIT, Rotation, encoder_face_shape,
    key_face_rect, key_face_shape, key_label_font_size, key_rotation, keyboard_bounds, matrix_gutter,
};
use pipette_layout::hit::hit_test;
use pipette_layout::matrix_wires::{Axis, build_matrix_wires, wire_label_point};
use pipette_layout::rect_union::{PathSegment, Point, Rect, compute_union_path};
use pipette_layout::{KleKey, MatrixPos};

use super::data::Slot;
use super::fill::Part;
use super::labels::{LabelRun, encoder_inner_rect, encoder_labels, key_labels, mask_inner_rect};
use super::legend::KeyLegend;

/// How far the keyboard focus ring runs outside a face, in design pixels.
const RING_GAP: f64 = 3.;

/// The outline of a key's face, unrotated.
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Rounded {
        rect: Rect,
        corner: f64,
    },
    /// A stepped or ISO key.
    Path(Vec<PathSegment>),
    /// An encoder direction.
    Circle {
        cx: f64,
        cy: f64,
        r: f64,
    },
}

impl Face {
    /// The smallest upright rectangle around the face.
    fn extent(&self) -> Rect {
        match self {
            Self::Rounded { rect, .. } => *rect,
            Self::Circle { cx, cy, r } => Rect { x: cx - r, y: cy - r, w: r * 2., h: r * 2. },
            Self::Path(path) => {
                let points = path.iter().filter_map(|segment| match *segment {
                    PathSegment::MoveTo(to) | PathSegment::LineTo(to) | PathSegment::ArcTo { to, .. } => {
                        Some(to)
                    }
                    PathSegment::Close => None,
                });
                rect_around(points)
            }
        }
    }
}

fn rect_around(points: impl Iterator<Item = Point>) -> Rect {
    let (mut min, mut max) = ((f64::INFINITY, f64::INFINITY), (f64::NEG_INFINITY, f64::NEG_INFINITY));
    for (x, y) in points {
        min = (min.0.min(x), min.1.min(y));
        max = (max.0.max(x), max.1.max(y));
    }
    if min.0 > max.0 {
        return Rect { x: 0., y: 0., w: 0., h: 0. };
    }
    Rect { x: min.0, y: min.1, w: max.0 - min.0, h: max.1 - min.1 }
}

fn corners(rect: Rect) -> [Point; 4] {
    let (x, y, right, bottom) = (rect.x, rect.y, rect.x + rect.w, rect.y + rect.h);
    [(x, y), (right, y), (right, bottom), (x, bottom)]
}

/// One key or encoder direction.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyShape {
    /// The key's index in the list the scene was built from.
    pub key: usize,
    pub slot: Option<Slot>,
    pub encoder: bool,
    pub face: Face,
    /// The inner rectangle of a tap/hold key and its corner radius.
    pub inner: Option<(Rect, f64)>,
    pub masked: bool,
    pub rotation: Option<Rotation>,
    pub labels: Vec<LabelRun>,
    /// The rotated centre of the face.
    pub center: Point,
    /// The upright rectangle around the rotated face and its 1px outline.
    pub bounds: Rect,
    /// The face grown by the gap of the keyboard focus ring, unrotated.
    pub ring: Face,
}

impl KeyShape {
    /// Where a point of the key's own coordinates is drawn.
    pub fn place(&self, point: Point) -> Point {
        self.rotation.map_or(point, |rotation| rotation.apply(point))
    }

    /// The upright rectangle around a part of the key, turned with it.
    pub fn part_bounds(&self, part: Part) -> Rect {
        match (part, self.inner) {
            (Part::Inner, Some((inner, _))) => {
                rect_around(corners(inner).into_iter().map(|point| self.place(point)))
            }
            _ => self.bounds,
        }
    }

    /// The point to aim at for `part`, such as for a test or a synthetic
    /// click: the centre of that part.
    pub fn part_point(&self, part: Part) -> Point {
        let extent = self.face.extent();
        match (part, self.inner) {
            (Part::Inner, Some((inner, _))) => self.place((inner.x + inner.w / 2., inner.y + inner.h / 2.)),
            // The top of a tap/hold key is outside its inner rectangle.
            (Part::Outer, Some((inner, _))) => {
                self.place((extent.x + extent.w / 2., (extent.y + inner.y) / 2.))
            }
            _ => self.center,
        }
    }
}

/// A wire of the matrix overlay.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub axis: Axis,
    pub points: Vec<Point>,
    pub labels: Vec<LabelRun>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wires {
    pub wires: Vec<Wire>,
    pub nodes: Vec<Point>,
}

/// Where the pointer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// The index in [`Scene::shapes`].
    pub shape: usize,
    pub slot: Slot,
    pub part: Part,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug)]
pub struct Scene {
    keys: Arc<[KleKey]>,
    pub scale: f64,
    pub bounds: Bounds,
    /// In drawing order.
    pub shapes: Vec<KeyShape>,
    pub wires: Option<Wires>,
}

impl Scene {
    pub fn build(
        keys: Arc<[KleKey]>,
        legends: &HashMap<Slot, KeyLegend>,
        scale: f64,
        wires: Option<&HashMap<MatrixPos, MatrixPos>>,
    ) -> Self {
        let font = key_label_font_size(scale);
        let layout = wires.map(|cells| build_matrix_wires(&keys, cells, scale, font));
        let gutter = matrix_gutter(layout.as_ref(), scale);
        let bounds = keyboard_bounds(&keys, scale, gutter);
        let wires = layout.map(|layout| {
            let origin = (bounds.origin_x, bounds.origin_y);
            let wires = [(Axis::Row, &layout.rows, gutter.left), (Axis::Col, &layout.cols, gutter.top)]
                .into_iter()
                .flat_map(|(axis, wires, band)| {
                    let layout = &layout;
                    wires.iter().map(move |wire| {
                        let text = gpui_kit::SharedString::from(wire.index.to_string());
                        let labels = wire.labels.iter().map(|label| {
                            let (x, y) = wire_label_point(*label, axis, layout, origin, band, font);
                            LabelRun { text: text.clone(), x, y, size: font, part: Part::Outer }
                        });
                        Wire { axis, points: wire.points.clone(), labels: labels.collect() }
                    })
                })
                .collect();
            Wires { wires, nodes: layout.nodes.iter().map(|node| (node.x, node.y)).collect() }
        });
        let shapes = keys.iter().enumerate().map(|(i, key)| shape(i, key, legends, scale)).collect();
        Self { keys, scale, bounds, shapes, wires }
    }

    /// The topmost key at `point`, in design pixels of the drawing. The key
    /// of `selected` is drawn over all others.
    pub fn hit(&self, point: Point, selected: Option<Slot>) -> Option<Hit> {
        let hit = hit_test(&self.keys, self.scale, point, selected.map(Slot::position))?;
        let shape = self.shapes.get(hit.index)?;
        let slot = shape.slot?;
        let (x, y) = hit.local;
        // The inner rectangle's outline counts as inside.
        let inside = |inner: &Rect| {
            x >= inner.x - 0.5
                && x <= inner.x + inner.w + 0.5
                && y >= inner.y - 0.5
                && y <= inner.y + inner.h + 0.5
        };
        let part = if shape.inner.as_ref().is_some_and(|(inner, _)| inside(inner)) {
            Part::Inner
        } else {
            Part::Outer
        };
        Some(Hit { shape: hit.index, slot, part })
    }

    /// The shape of a slot; the first one if a layout repeats it.
    pub fn find(&self, slot: Slot) -> Option<usize> {
        self.shapes.iter().position(|shape| shape.slot == Some(slot))
    }

    /// The first (or last) key in reading order.
    pub fn edge(&self, last: bool) -> Option<usize> {
        let row = KEY_UNIT * self.scale / 2.;
        let order = |i: &usize| {
            let (x, y) = self.shapes.get(*i).map_or((0., 0.), |shape| shape.center);
            (((y / row).round()) as i64, x as i64)
        };
        let all = (0..self.shapes.len()).filter(|&i| self.shapes.get(i).is_some_and(|s| s.slot.is_some()));
        if last { all.max_by_key(order) } else { all.min_by_key(order) }
    }

    /// The nearest key from `from` towards `direction`, favouring keys in
    /// line with it.
    pub fn neighbour(&self, from: usize, direction: Direction) -> Option<usize> {
        let (x, y) = self.shapes.get(from)?.center;
        self.shapes
            .iter()
            .enumerate()
            .filter(|(i, shape)| *i != from && shape.slot.is_some())
            .filter_map(|(i, shape)| {
                let (dx, dy) = (shape.center.0 - x, shape.center.1 - y);
                let (ahead, aside) = match direction {
                    Direction::Left => (-dx, dy),
                    Direction::Right => (dx, dy),
                    Direction::Up => (-dy, dx),
                    Direction::Down => (dy, dx),
                };
                // Keys less than a quarter unit ahead are beside, not ahead.
                (ahead > KEY_UNIT * self.scale / 4.).then(|| (i, ahead + aside.abs() * 2.))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
}

fn shape(index: usize, key: &KleKey, legends: &HashMap<Slot, KeyLegend>, scale: f64) -> KeyShape {
    let slot = Slot::of(key);
    let legend = slot.and_then(|slot| legends.get(&slot));
    let empty = KeyLegend::default();
    let legend = legend.unwrap_or(&empty);
    let rotation = key_rotation(key, scale);
    let (face, inner, labels) = if key.is_encoder() {
        let circle = encoder_face_shape(key, scale);
        let inner = legend.masked.then(|| encoder_inner_rect(circle));
        let face = Face::Circle { cx: circle.cx, cy: circle.cy, r: circle.r };
        (face, inner, encoder_labels(legend, circle, scale))
    } else {
        let rect = key_face_rect(key, scale);
        let face = match key_face_shape(key, scale) {
            pipette_layout::geometry::FaceShape::Path(path) => Face::Path(path),
            pipette_layout::geometry::FaceShape::Rect { rect, corner } => Face::Rounded { rect, corner },
        };
        let inner = if legend.masked { mask_inner_rect(rect, scale) } else { None };
        (face, inner, key_labels(legend, rect, scale))
    };
    let extent = face.extent();
    let place = |point: Point| rotation.map_or(point, |rotation| rotation.apply(point));
    // The main rectangle's centre, also for a stepped or ISO key.
    let main = if key.is_encoder() { extent } else { key_face_rect(key, scale) };
    let outline = Rect { x: extent.x - 0.5, y: extent.y - 0.5, w: extent.w + 1., h: extent.h + 1. };
    KeyShape {
        key: index,
        slot,
        encoder: key.is_encoder(),
        inner,
        masked: legend.masked,
        rotation,
        labels,
        center: place((main.x + main.w / 2., main.y + main.h / 2.)),
        bounds: rect_around(corners(outline).into_iter().map(place)),
        ring: ring(key, &face, scale),
        face,
    }
}

/// The face grown by [`RING_GAP`] on every side.
fn ring(key: &KleKey, face: &Face, scale: f64) -> Face {
    match face {
        Face::Rounded { rect, corner } => Face::Rounded {
            rect: Rect {
                x: rect.x - RING_GAP,
                y: rect.y - RING_GAP,
                w: rect.w + RING_GAP * 2.,
                h: rect.h + RING_GAP * 2.,
            },
            corner: corner + RING_GAP,
        },
        Face::Circle { cx, cy, r } => Face::Circle { cx: *cx, cy: *cy, r: r + RING_GAP },
        Face::Path(_) => {
            let (s, spacing) = (KEY_UNIT * scale, KEY_SPACING * scale);
            let main =
                Rect { x: s * key.x, y: s * key.y, w: s * key.width - spacing, h: s * key.height - spacing };
            let second = Rect {
                x: main.x + s * key.x2,
                y: main.y + s * key.y2,
                w: s * key.width2 - spacing,
                h: s * key.height2 - spacing,
            };
            let inset = KEY_FACE_INSET * scale - RING_GAP;
            Face::Path(compute_union_path(main, second, s * KEY_ROUNDNESS + RING_GAP, inset))
        }
    }
}
