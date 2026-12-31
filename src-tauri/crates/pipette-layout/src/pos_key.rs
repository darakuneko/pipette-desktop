// SPDX-License-Identifier: GPL-2.0-or-later
//! The "row,col" string used for per-position lookups. It is stored in the
//! finger assignment overrides, so its format must not change.

use crate::js::number_to_string;

/// `(row, col)` as `"row,col"`.
pub fn pos_key(row: impl Into<f64>, col: impl Into<f64>) -> String {
    format!("{},{}", number_to_string(row.into()), number_to_string(col.into()))
}

/// `(idx, dir)` as `"idx,dir"`, the encoder counterpart of [`pos_key`].
pub fn encoder_pos_key(idx: impl Into<f64>, dir: impl Into<f64>) -> String {
    pos_key(idx, dir)
}
