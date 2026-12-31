// SPDX-License-Identifier: GPL-2.0-or-later
//! The View Matrix map as the settings keep it (`view-matrix.ts`): the logical
//! place of a key where it differs from its own, by the key's "row,col". It
//! orders Auto Move, Shift ranges and pastes, and nothing on the keyboard.

use std::collections::HashMap;

use pipette_js_json::{Object, Value};
use pipette_layout::{KleKey, MatrixPos};
use pipette_session::view_position;

/// Which of a key's two places is changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Row,
    Col,
}

/// The place of the key at `pos` in the View Matrix.
pub fn effective_cell(view_matrix: Option<&Value>, pos: MatrixPos) -> MatrixPos {
    let (row, col) = view_position(view_matrix, pos);
    MatrixPos::new(row as u32, col as u32)
}

/// The places of every switch of the layout, layout option variants that are
/// not shown included.
pub fn effective_cells(view_matrix: Option<&Value>, keys: &[KleKey]) -> HashMap<MatrixPos, MatrixPos> {
    keys.iter()
        .filter(|key| !key.decal)
        .filter_map(KleKey::matrix_pos)
        .map(|pos| (pos, effective_cell(view_matrix, pos)))
        .collect()
}

/// The map with `value` on one axis of every key of `selection`; each keeps
/// its other place. A key back on its own place has no entry, and a map with
/// no entry is `{}`, which is what removes the saved one.
pub fn with_axis(current: Option<&Value>, selection: &[MatrixPos], axis: Axis, value: u32) -> Value {
    let mut next = current.and_then(Value::as_object).cloned().unwrap_or_default();
    for &pos in selection {
        let mut cell = effective_cell(current, pos);
        match axis {
            Axis::Row => cell.row = value,
            Axis::Col => cell.col = value,
        }
        if cell == pos {
            next.remove(&pos.pos_key());
        } else {
            let mut entry = Object::new();
            entry.insert("row", Value::Number(cell.row.into()));
            entry.insert("col", Value::Number(cell.col.into()));
            next.insert(pos.pos_key().as_str(), Value::Object(entry));
        }
    }
    Value::Object(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(row: u32, col: u32) -> MatrixPos {
        MatrixPos::new(row, col)
    }

    fn map(text: &str) -> Value {
        pipette_js_json::parse(text).unwrap()
    }

    fn written(value: &Value) -> String {
        pipette_js_json::stringify(value)
    }

    #[test]
    fn a_new_place_is_stored_and_the_own_place_is_not() {
        let next = with_axis(None, &[pos(1, 2)], Axis::Row, 3);
        assert_eq!(written(&next), r#"{"1,2":{"row":3,"col":2}}"#);
        // Back on its own place the last entry goes, and the map stays a map.
        let back = with_axis(Some(&next), &[pos(1, 2)], Axis::Row, 1);
        assert_eq!(written(&back), "{}");
    }

    #[test]
    fn a_selection_keeps_each_keys_other_place() {
        let current = map(r#"{"0,0":{"row":0,"col":5}}"#);
        let next = with_axis(Some(&current), &[pos(0, 0), pos(2, 1)], Axis::Row, 4);
        assert_eq!(written(&next), r#"{"0,0":{"row":4,"col":5},"2,1":{"row":4,"col":1}}"#);
        assert_eq!(effective_cell(Some(&next), pos(2, 1)), pos(4, 1));
        assert_eq!(effective_cell(Some(&next), pos(3, 3)), pos(3, 3));
    }
}
