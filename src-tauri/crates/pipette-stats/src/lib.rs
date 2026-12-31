// SPDX-License-Identifier: GPL-2.0-or-later
//! The calculations the Analyze screens and the typing test share, with the
//! results of the web app's TypeScript.
//!
//! Times are milliseconds since the Unix epoch as `f64`, the way the
//! analytics rows hold them. Everything that reads the local clock takes a
//! [`LocalZone`].

pub mod benchmarks;
pub mod bucket;
pub mod duration_buckets;
pub mod format;
pub mod js;
pub mod kspc;
pub mod locale;
pub mod results;
pub mod wpm;
pub mod zone;

/// The longest gap between two polled matrix frames that still counts as
/// continuous observation (the typing analytics ingest refuses a longer one).
pub const OBSERVATION_HOLE_MS: f64 = 200.0;

/// Glyph a stat card shows for a figure it has no data for.
pub const EMPTY_STAT_VALUE: &str = "—";

pub use zone::{LocalParts, LocalZone, RangeMs};
