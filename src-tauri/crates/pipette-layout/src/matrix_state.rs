// SPDX-License-Identifier: GPL-2.0-or-later
//! The switch matrix state of the matrix tester.

use indexmap::IndexSet;

use crate::types::MatrixPos;

/// How often the matrix tester polls, as vial-gui does.
pub const POLL_INTERVAL_MS: u64 = 20;

/// The pressed positions of a matrix state reply: one bit per switch, each
/// row in `ceil(cols / 8)` bytes with column 0 in the last one. Switches past
/// the end of the data are not pressed.
pub fn parse_matrix_state(data: &[u8], rows: u32, cols: u32) -> IndexSet<MatrixPos> {
    let mut pressed = IndexSet::new();
    let row_size = u64::from(cols.div_ceil(8));
    if row_size == 0 {
        return pressed;
    }
    let length = data.len() as u64;

    // Only the rows and columns the data reaches are visited, so the work is
    // bounded by its length whatever the matrix size claims to be.
    for row in (0..rows).take_while(|&row| u64::from(row) * row_size < length) {
        let start = u64::from(row) * row_size;
        // The row's last bytes, holding its first columns, may be missing.
        let missing = (start + row_size).saturating_sub(length);
        let first = u32::try_from(missing * 8).unwrap_or(u32::MAX);
        for col in first..cols {
            let index = start + (row_size - 1 - u64::from(col / 8));
            let byte = usize::try_from(index).ok().and_then(|index| data.get(index));
            if byte.is_some_and(|byte| (byte >> (col % 8)) & 1 == 1) {
                pressed.insert(MatrixPos::new(row, col));
            }
        }
    }
    pressed
}
