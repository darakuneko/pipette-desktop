// SPDX-License-Identifier: GPL-2.0-or-later
//! Auto Move and the choices made after a keycode is picked, as pure
//! decisions (`keymap-auto-advance.ts`, `view-matrix.ts`,
//! `selectable-keys.ts` and `useKeymapSelectionHandlers.ts`).

use pipette_js_json::Value;
use pipette_keycodes::KeycodeTable;
use pipette_layout::{KleKey, LayoutOptionValues, MatrixPos};

/// The keys a user can select, paste onto and be advanced to: no encoders or
/// decals, and only the chosen variant of each layout option (option 0 when
/// none is chosen).
pub fn selectable_keys(keys: &[KleKey], options: &LayoutOptionValues) -> Vec<MatrixPos> {
    keys.iter()
        .filter(|key| !key.decal)
        .filter(|key| {
            if key.layout_index < 0.0 {
                return true;
            }
            let chosen = options.get(&(key.layout_index as u32)).copied().unwrap_or(0);
            key.layout_option == f64::from(chosen)
        })
        .filter_map(KleKey::matrix_pos)
        .collect()
}

/// The place of the key at `pos` in the View Matrix: its override, where it
/// has one, else its own row and column.
pub fn view_position(view_matrix: Option<&Value>, pos: MatrixPos) -> (f64, f64) {
    let cell = view_matrix
        .and_then(Value::as_object)
        .and_then(|cells| cells.get(&pos.pos_key()))
        .and_then(Value::as_object);
    let part = |name: &str, own: u32| match cell.and_then(|c| c.get(name)) {
        Some(Value::Number(n)) => *n,
        _ => f64::from(own),
    };
    (part("row", pos.row), part("col", pos.col))
}

/// The order Auto Move walks `keys` in.
pub fn sort_by_view_matrix(keys: &[MatrixPos], view_matrix: Option<&Value>) -> Vec<MatrixPos> {
    let mut sorted: Vec<_> =
        keys.iter().enumerate().map(|(i, &k)| (view_position(view_matrix, k), k, i)).collect();
    sorted.sort_by(|a, b| {
        a.0.0
            .total_cmp(&b.0.0)
            .then(a.0.1.total_cmp(&b.0.1))
            .then((a.1.row, a.1.col).cmp(&(b.1.row, b.1.col)))
            .then(a.2.cmp(&b.2))
    });
    sorted.into_iter().map(|(_, k, _)| k).collect()
}

/// The key after `from`, or `None` when `from` is not walked or is last.
pub fn next_advance_key(walk: &[MatrixPos], from: MatrixPos) -> Option<MatrixPos> {
    let index = walk.iter().position(|&k| k == from)?;
    walk.get(index + 1).copied()
}

/// The keys a paste of `count` keycodes onto `target` writes, in order;
/// what does not fit before the end of the walk is left out.
pub fn paste_targets(walk: &[MatrixPos], target: MatrixPos, count: usize) -> Vec<MatrixPos> {
    let Some(start) = walk.iter().position(|&k| k == target) else { return Vec::new() };
    walk.iter().skip(start).take(count).copied().collect()
}

/// The keycode a pick writes: with the inner part selected, the outer part of
/// `current` stays.
pub fn resolve_keycode(table: &KeycodeTable, current: i64, picked: i64, inner_selected: bool) -> i64 {
    if !inner_selected {
        return picked;
    }
    if table.is_lm_keycode(current) {
        let mask = table.resolve("QMK_LM_MASK").unwrap_or(0);
        return (current & !mask) | (picked & mask);
    }
    (current & 0xff00) | (picked & 0x00ff)
}

/// What the selection does after a pick on a selected key has landed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterPick {
    /// The picked keycode takes an inner key: select it.
    SelectInnerPart,
    MoveTo(MatrixPos),
    Stay,
}

pub fn after_pick(
    walk: &[MatrixPos],
    selected: MatrixPos,
    auto_advance: bool,
    inner_selected: bool,
    picked_takes_inner: bool,
) -> AfterPick {
    if !inner_selected && picked_takes_inner && auto_advance {
        return AfterPick::SelectInnerPart;
    }
    match next_advance_key(walk, selected) {
        Some(next) if auto_advance => AfterPick::MoveTo(next),
        _ => AfterPick::Stay,
    }
}

/// What the popover does after its write has landed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopoverStep {
    Keep,
    MoveTo(MatrixPos),
    Close,
}

/// `key` is the popover's key, `None` for an encoder, which is never walked.
/// `stay_open` is a pick awaiting its inner key. `drawn` says whether a key
/// is on screen to anchor the popover to.
pub fn after_popover_confirm(
    walk: &[MatrixPos],
    key: Option<MatrixPos>,
    auto_advance: bool,
    stay_open: bool,
    drawn: impl Fn(MatrixPos) -> bool,
) -> PopoverStep {
    if stay_open {
        return PopoverStep::Keep;
    }
    let next = key.filter(|_| auto_advance).and_then(|from| next_advance_key(walk, from));
    match next.filter(|&pos| drawn(pos)) {
        Some(next) => PopoverStep::MoveTo(next),
        None => PopoverStep::Close,
    }
}

/// Tells whether a selection is still the one a write was started from: every
/// change of the selection or popover bumps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectionEpoch(u64);

impl SelectionEpoch {
    pub fn bump(&mut self) -> Self {
        self.0 += 1;
        *self
    }
}
