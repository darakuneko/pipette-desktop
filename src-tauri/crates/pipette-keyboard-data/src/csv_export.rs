// SPDX-License-Identifier: GPL-2.0-or-later
//! CSV text (`src/shared/csv-export.ts`): a header row, escaped fields and
//! `\n` line ends.

use pipette_js_json::Value;

use crate::js;

/// One field; `None` is `undefined`. A text that a spreadsheet would read as
/// a formula starts with `'`.
pub fn escape_csv_field(value: Option<&Value>) -> String {
    let text = match value {
        None | Some(Value::Null) => String::new(),
        value => pipette_js_json::js_string(value),
    };
    // Leading whitespace goes first, so that it cannot hide a formula.
    let text = text.trim_start_matches(['\t', '\r', '\n', ' ']);
    let text = if text.starts_with(['=', '+', '-', '@']) { format!("'{text}") } else { text.to_owned() };
    if text.contains([',', '"', '\n']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
}

pub fn build_csv(headers: &[&str], rows: &[Vec<Option<Value>>]) -> String {
    let mut lines = vec![headers.join(",")];
    lines.extend(
        rows.iter().map(|row| {
            row.iter().map(|value| escape_csv_field(value.as_ref())).collect::<Vec<_>>().join(",")
        }),
    );
    lines.join("\n")
}

/// A number as a CSV field.
pub fn csv_number(n: f64) -> Option<Value> {
    Some(js::num(n))
}

/// A text as a CSV field.
pub fn csv_text(s: &str) -> Option<Value> {
    Some(js::text(s))
}
