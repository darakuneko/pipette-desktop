// SPDX-License-Identifier: GPL-2.0-or-later
//! The seeded dataset of the view goldens and how a view's recorded output is
//! compared.

#![allow(dead_code, clippy::unwrap_used)]

use pipette_analyze::SummaryItem;
use pipette_analyze::chart::Tooltip;
use pipette_analyze::color::{Color, Hsl, Rgba};
use pipette_analyze::filters::{FingerAssignments, Granularity};
use pipette_analyze::snapshot::KeymapSnapshot;
use pipette_i18n::Catalog;
use pipette_keycodes::KeycodeTable;
use pipette_stats::locale::Locale;
use pipette_stats::{LocalZone, RangeMs};
use serde_json::{Value, json};

use pipette_analyze::bigram::{FingerPair, FingerPairs};
use pipette_layout::ergonomics::FingerType;

use super::*;

pub const LOCALE: Locale = Locale::EnUs;
pub const DAY_MS: f64 = 86_400_000.0;

pub struct Data {
    pub raw: Value,
    pub zone: LocalZone,
    pub table: KeycodeTable,
    pub catalog: Catalog,
    pub range: RangeMs,
    pub now: f64,
    pub snapshot: KeymapSnapshot,
    pub fingers: FingerAssignments,
}

pub fn load() -> (Data, Vec<Call>) {
    let dataset = calls("view-data").remove(0);
    let views = calls("view");
    let raw = dataset.result.clone();
    let first = &views[0];
    let data = Data {
        zone: first.zone.clone(),
        table: first.table.clone(),
        catalog: Catalog::english(),
        range: range(&raw["range"]),
        now: num(&raw["now"]),
        snapshot: snapshot(&raw["snapshot"]).unwrap(),
        fingers: assignments(&raw["fingers"]).unwrap(),
        raw,
    };
    (data, views)
}

pub fn css(color: Color) -> String {
    let n = pipette_stats::js::number;
    match color {
        Color::Token(token) => format!("var(--color-{})", token.name()),
        Color::Hsl(Hsl { h, s, l }) => format!("hsl({}, {}%, {}%)", n(h), n(s), n(l)),
        Color::Rgba(Rgba { r, g, b, a }) => format!("rgba({r}, {g}, {b}, {a:.3})"),
    }
}

/// A tooltip as the text the web app renders.
pub fn tooltip(tip: &Tooltip) -> String {
    tip.header
        .iter()
        .cloned()
        .chain(tip.rows.iter().map(|r| format!("{}: {}", r.label, r.value)))
        .chain(tip.footer.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The same from a recorded tooltip of a chart's own layout: a header and a
/// formatted line per series.
pub fn recorded_tooltip(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        _ => value["header"]
            .as_str()
            .map(str::to_owned)
            .into_iter()
            .chain(list(&value["lines"]).iter().map(|l| text(&l[2]).to_owned()))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

pub fn items_json(items: &[SummaryItem]) -> Value {
    items
        .iter()
        .map(|i| {
            json!({
                "labelKey": i.label_key,
                "value": i.value,
                "unit": i.unit,
                "context": i.context,
                "descriptionKey": i.description_key,
                "descriptionParams": i.description_params,
            })
        })
        .collect()
}

#[track_caller]
pub fn check_items(call: &Call, items: &[SummaryItem]) {
    check(&call.result["items"][0], items_json(items), call.context());
}

pub fn chart(call: &Call, index: usize) -> &Value {
    &call.result["charts"][index]
}

#[track_caller]
pub fn check_tooltips(call: &Call, index: usize, tooltips: impl IntoIterator<Item = String>) {
    let expected: Vec<String> = list(&chart(call, index)["tooltips"]).iter().map(recorded_tooltip).collect();
    check(&json!(expected), tooltips.into_iter().collect::<Vec<_>>(), call.context());
}

#[track_caller]
pub fn check_fills(call: &Call, index: usize, fills: impl IntoIterator<Item = Color>) {
    let fills: Vec<String> = fills.into_iter().map(css).collect();
    check(&chart(call, index)["fills"], fills, call.context());
}

/// The chart's rows, with only the properties in `keys`.
#[track_caller]
pub fn check_rows(call: &Call, index: usize, keys: &[&str], rows: Value) {
    let expected: Value = list(&chart(call, index)["data"]).iter().map(|r| pick(r, keys)).collect();
    let rows: Value = list(&rows).iter().map(|r| pick(r, keys)).collect();
    check(&expected, rows, call.context());
}

#[track_caller]
pub fn check_ticks(call: &Call, index: usize, axis: usize, format: impl Fn(f64) -> String) {
    for pair in list(&chart(call, index)["tickLabels"][axis]) {
        check(&pair[1], format(num(&pair[0])), format!("tick {} of {}", pair[0], call.context()));
    }
}

pub fn granularity(value: &Value) -> Granularity {
    opt_num(value).map_or(Granularity::Auto, Granularity::Ms)
}

/// The views checked by `views_keys.rs`; `views.rs` checks the others.
pub const KEY_VIEWS: [&str; 8] =
    ["ergonomics", "learning", "layer", "duration", "tapping-term", "bigrams", "heatmap", "comparison"];

/// Totals by finger pair, from a map keyed `left-index_right-pinky`.
pub fn pairs(v: &Value) -> FingerPairs {
    entries(v)
        .iter()
        .map(|(id, total)| {
            let (prev, curr) = text(id).split_once('_').unwrap();
            let pair = FingerPair(FingerType::from_name(prev).unwrap(), FingerType::from_name(curr).unwrap());
            (pair, hist_total(total))
        })
        .collect()
}
