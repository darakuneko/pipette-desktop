// SPDX-License-Identifier: GPL-2.0-or-later
//! Which keys are shown for the chosen layout options, and where.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::js::number_to_string;
use crate::layout_options::LayoutOptionValues;
use crate::rotate::rotate_point;
use crate::types::KleKey;

/// Whether the key has a secondary rectangle (stepped, ISO enter, etc.).
pub fn has_secondary_rect(key: &KleKey) -> bool {
    key.width2 != key.width || key.height2 != key.height || key.x2 != 0.0 || key.y2 != 0.0
}

/// The top-left corner of the key's bounding box after rotation, as
/// vial-gui's `polygon.boundingRect().topLeft()`.
fn visual_min_pos(key: &KleKey) -> (f64, f64) {
    let primary = [
        (key.x, key.y),
        (key.x + key.width, key.y),
        (key.x + key.width, key.y + key.height),
        (key.x, key.y + key.height),
    ];
    let secondary = has_secondary_rect(key).then_some([
        (key.x + key.x2, key.y + key.y2),
        (key.x + key.x2 + key.width2, key.y + key.y2),
        (key.x + key.x2 + key.width2, key.y + key.y2 + key.height2),
        (key.x + key.x2, key.y + key.y2 + key.height2),
    ]);

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    for &(px, py) in primary.iter().chain(secondary.iter().flatten()) {
        let (rx, ry) = rotate_point(px, py, key.rotation, key.rotation_x, key.rotation_y);
        if rx < min_x {
            min_x = rx;
        }
        if ry < min_y {
            min_y = ry;
        }
    }
    (min_x, min_y)
}

/// The option chosen for a layout index, if one is set.
fn selected(options: &LayoutOptionValues, layout_index: f64) -> Option<f64> {
    let index = layout_index as u32;
    if f64::from(index) != layout_index {
        return None;
    }
    options.get(&index).map(|&option| f64::from(option))
}

/// The key of one (layout index, layout option) pair.
fn group(index: f64, option: f64) -> (String, String) {
    (number_to_string(index), number_to_string(option))
}

/// How far each key moves so that its chosen layout option sits where option 0
/// does, as vial-gui's keyboard_widget.py does; `None` when no key moves.
fn shifts(keys: &[KleKey], options: &LayoutOptionValues) -> Option<Vec<(f64, f64)>> {
    if options.values().all(|&option| option == 0) {
        return None;
    }

    let mut min_pos: HashMap<(String, String), (f64, f64)> = HashMap::new();
    for key in keys {
        if key.layout_index < 0.0 {
            continue;
        }
        let (x, y) = visual_min_pos(key);
        min_pos
            .entry(group(key.layout_index, key.layout_option))
            .and_modify(|current| {
                if x < current.0 {
                    current.0 = x;
                }
                if y < current.1 {
                    current.1 = y;
                }
            })
            .or_insert((x, y));
    }

    let shift = |key: &KleKey| -> Option<(f64, f64)> {
        if key.layout_index < 0.0 {
            return None;
        }
        let option = selected(options, key.layout_index).unwrap_or(0.0);
        if option == 0.0 || key.layout_option != option {
            return None;
        }
        let first = min_pos.get(&group(key.layout_index, 0.0))?;
        let own = min_pos.get(&group(key.layout_index, option))?;
        let (dx, dy) = (first.0 - own.0, first.1 - own.1);
        (dx != 0.0 || dy != 0.0).then_some((dx, dy))
    };

    let shifts: Vec<Option<(f64, f64)>> = keys.iter().map(shift).collect();
    shifts.iter().any(Option::is_some).then(|| shifts.into_iter().map(Option::unwrap_or_default).collect())
}

/// A copy of the key moved by (dx, dy), its rotation center with it.
fn moved(key: &KleKey, (dx, dy): (f64, f64)) -> KleKey {
    let mut key = key.clone();
    if dx != 0.0 || dy != 0.0 {
        key.x += dx;
        key.y += dy;
        key.rotation_x += dx;
        key.rotation_y += dy;
    }
    key
}

/// Moves the keys of each chosen layout option to where option 0 sits. The
/// input is returned, not copied, when nothing moves.
///
/// Call it with all keys, before [`filter_visible_keys`]: option 0's keys are
/// needed to compute the position.
pub fn reposition_layout_keys<'a>(keys: &'a [KleKey], options: &LayoutOptionValues) -> Cow<'a, [KleKey]> {
    match shifts(keys, options) {
        Some(shifts) => Cow::Owned(keys.iter().zip(shifts).map(|(key, shift)| moved(key, shift)).collect()),
        None => Cow::Borrowed(keys),
    }
}

/// Whether a key is drawn: decals never are, and a layout option key only
/// when its option is the chosen one (option 0 for an index that is not set).
/// With no options at all, every option is shown.
fn is_visible(key: &KleKey, options: &LayoutOptionValues) -> bool {
    if key.decal {
        return false;
    }
    if key.layout_index < 0.0 || options.is_empty() {
        return true;
    }
    key.layout_option == selected(options, key.layout_index).unwrap_or(0.0)
}

/// The keys to draw, without moving any.
pub fn filter_visible_keys(keys: &[KleKey], options: &LayoutOptionValues) -> Vec<KleKey> {
    keys.iter().filter(|key| is_visible(key, options)).cloned().collect()
}

/// The keys the keyboard drawing shows: repositioned, then filtered. Only the
/// shown keys are copied.
pub fn visible_keys(keys: &[KleKey], options: &LayoutOptionValues) -> Vec<KleKey> {
    let shifts = shifts(keys, options);
    keys.iter()
        .enumerate()
        .filter(|(_, key)| is_visible(key, options))
        .map(|(i, key)| moved(key, shifts.as_ref().map_or((0.0, 0.0), |shifts| shifts[i])))
        .collect()
}
