// SPDX-License-Identifier: GPL-2.0-or-later
//! Which key or encoder is under a point of the keyboard drawing.

use crate::geometry::{encoder_face_shape, key_face_shape, key_rotation};
use crate::rect_union::Point;
use crate::types::{KeyPosition, KleKey};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyHit {
    /// The key's index in the list given to [`hit_test`].
    pub index: usize,
    /// The point in the key's own unrotated coordinates, for testing against
    /// its parts, such as the inner rectangle of a tap/hold key.
    pub local: Point,
}

fn hit(key: &KleKey, scale: f64, point: Point) -> Option<Point> {
    let local = key_rotation(key, scale).map_or(point, |rotation| rotation.apply_inverse(point));
    let inside = if key.is_encoder() {
        let circle = encoder_face_shape(key, scale);
        circle.r > 0.0 && (local.0 - circle.cx).hypot(local.1 - circle.cy) <= circle.r
    } else {
        key_face_shape(key, scale).contains(local)
    };
    inside.then_some(local)
}

/// The topmost of the visible keys at `point`, in the coordinates of the
/// drawing (those of [`keyboard_bounds`](crate::geometry::keyboard_bounds)).
/// Keys are drawn in list order, and those at the `selected` position over
/// all others.
pub fn hit_test(
    visible_keys: &[KleKey],
    scale: f64,
    point: Point,
    selected: Option<KeyPosition>,
) -> Option<KeyHit> {
    let is_selected = |key: &KleKey| {
        (key.matrix_pos().is_some() || key.encoder_pos().is_some()) && selected == Some(key.position)
    };
    let find = |on_top: bool| {
        visible_keys
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, key)| is_selected(key) == on_top)
            .find_map(|(index, key)| hit(key, scale, point).map(|local| KeyHit { index, local }))
    };
    find(true).or_else(|| find(false))
}
