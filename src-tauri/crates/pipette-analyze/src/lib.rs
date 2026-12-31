// SPDX-License-Identifier: GPL-2.0-or-later
//! The calculations of the Analyze screens, with the results of the web app's
//! TypeScript. They differ from it where a stored value is far outside what
//! the app writes (lengths are bounded), where something stored is unknown to
//! this version (a write keeps it) and in the learning curve's first day
//! (it counts).
//!
//! Functions take the rows the typing analytics queries answer and give what
//! a view draws: series, domains, ticks, labels, tooltip rows, stat cards
//! and CSV text. Nothing here fetches. Colours are token names or numbers
//! ([`color`]). Texts come from a [`pipette_i18n::Catalog`]; what reads the
//! local clock takes a [`pipette_stats::LocalZone`].

pub mod activity;
pub mod bigram;
pub mod bucket;
pub mod by_app;
pub mod calendar;
pub mod chart;
pub mod color;
pub mod csv;
pub mod duration;
pub mod ergonomics;
pub mod error_proxy;
pub mod export;
pub mod filters;
pub mod heatmap;
pub mod interval;
pub mod labels;
pub mod layer;
pub mod layout_comparison;
pub mod learning_curve;
pub mod profile;
pub mod range;
pub mod rollover;
pub mod sessions;
pub mod snapshot;
pub mod streak;
pub mod tapping_term;
mod text;
pub mod typist;
pub mod weekly;
pub mod wpm;

pub use pipette_stats::format::SummaryItem;
pub use pipette_stats::{EMPTY_STAT_VALUE, LocalZone, RangeMs};
