// SPDX-License-Identifier: GPL-2.0-or-later
// An unlocked keyboard with known keys, for the edit and apply tests.

use pipette_session::*;

use super::*;

// The first byte of each write request.
pub const SET_KEYCODE: u8 = 0x05;
pub const SET_MACRO: u8 = 0x0f;

pub fn key(row: u8, col: u8) -> Slot {
    Slot::Key { row, col }
}

/// A connected keyboard, unlocked, with three keys set to A, B and C.
pub fn editing() -> Harness {
    let mut h = Harness::connected();
    h.unlock();
    for (col, code) in [(0, KC_A), (1, KC_B), (2, KC_C)] {
        h.set_key(1, 0, col, code).unwrap();
    }
    h.disconnect();
    h.connect();
    h.unlock();
    h.rig.clear_log();
    h
}

pub fn row(h: &Harness) -> [i64; 3] {
    [h.key(1, 0, 0), h.key(1, 0, 1), h.key(1, 0, 2)]
}

pub fn device_row(h: &Harness) -> [i64; 3] {
    [0, 1, 2].map(|col| i64::from(h.rig.device_key(1, 0, col)))
}

pub fn codes(codes: [u16; 3]) -> [i64; 3] {
    codes.map(i64::from)
}

pub fn undo(h: &mut Harness) -> BatchResult {
    let ticket = h.on().undo(None);
    h.answer(ticket)
}

pub fn redo(h: &mut Harness) -> BatchResult {
    let ticket = h.on().redo(None);
    h.answer(ticket)
}

pub fn set_keys(h: &mut Harness, writes: Vec<KeyWrite>) -> Result<(), BulkWriteError> {
    let ticket = h.on().set_keys(writes, SetKeysOptions::default());
    h.answer(ticket)
}

pub fn layer_one(writes: &[(u8, u16)]) -> Vec<KeyWrite> {
    writes.iter().map(|&(col, keycode)| KeyWrite { layer: 1, row: 0, col, keycode }).collect()
}
