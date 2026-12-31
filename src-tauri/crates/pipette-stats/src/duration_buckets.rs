// SPDX-License-Identifier: GPL-2.0-or-later
//! The keypress-duration histogram grid the typing analytics bucket against
//! (`bigram_bucket.rs` of `pipette-typing-analytics` holds the same bounds).

/// Exclusive upper bound of each bucket, in ms.
pub const DURATION_BUCKET_UPPER_BOUNDS_MS: [f64; 8] =
    [50.0, 80.0, 110.0, 140.0, 180.0, 250.0, 400.0, f64::INFINITY];

/// The estimated centre of each bucket, in ms; the last is a long-hold
/// estimate.
pub const DURATION_BUCKET_CENTERS_MS: [f64; 8] = [25.0, 65.0, 95.0, 125.0, 160.0, 215.0, 325.0, 600.0];

/// A display upper bound for the open top bucket.
pub const DURATION_BUCKET_SYNTHETIC_TOP_UPPER_MS: f64 =
    2.0 * DURATION_BUCKET_CENTERS_MS[7] - DURATION_BUCKET_UPPER_BOUNDS_MS[6];

/// The inclusive lower bound of bucket `index`.
pub fn duration_bucket_lower_bound_ms(index: usize) -> f64 {
    if index == 0 { 0.0 } else { DURATION_BUCKET_UPPER_BOUNDS_MS[index - 1] }
}
