// SPDX-License-Identifier: GPL-2.0-or-later
//! The export's CSV files, one per category, of the data the charts draw.
//! Every builder takes the rows of its queries; a query that failed gives
//! none.

mod activity;
mod keys;
mod layout;

use pipette_js_json::Value;
use pipette_keyboard_data::csv_export::{build_csv, csv_number, csv_text};
use pipette_stats::js;
use serde::Serialize;

pub use activity::*;
pub use keys::*;
pub use layout::*;

/// A file of the bundle: the name's last part and its text.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CsvBundleEntry {
    pub slug: &'static str,
    pub content: String,
}

pub(crate) type Field = Option<Value>;

pub(crate) fn text(value: &str) -> Field {
    csv_text(value)
}

pub(crate) fn number(value: f64) -> Field {
    if value.is_finite() { csv_number(value) } else { csv_text(&js::number(value)) }
}

/// The number, or an empty field.
pub(crate) fn optional(value: Option<f64>) -> Field {
    value.map_or_else(|| text(""), number)
}

pub(crate) fn one_decimal(value: f64) -> f64 {
    js::round(value * 10.0) / 10.0
}

pub(crate) fn flag(value: bool) -> Field {
    number(if value { 1.0 } else { 0.0 })
}

pub(crate) fn entry(slug: &'static str, headers: &[&str], rows: &[Vec<Field>]) -> CsvBundleEntry {
    CsvBundleEntry { slug, content: build_csv(headers, rows) }
}
