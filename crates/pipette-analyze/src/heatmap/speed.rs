// SPDX-License-Identifier: GPL-2.0-or-later
//! Reach interval: how slow the average reach into each key is, from the
//! pairs' second keys. The pairs carry no layer, so a keycode's figure is the
//! same on every layer.

use std::collections::HashMap;

use indexmap::IndexMap;
use pipette_keycodes::{KeycodeTable, keycode_group};
use pipette_stats::js;
use pipette_typing_analytics::bigram_aggregate::avg_iki_from_hist;
use serde::Serialize;

use super::{LayerKeycodes, fill_by_pos};
use crate::bigram::{BigramEntry, HistTotal, QmkByCode, parse_bigram_id};
use crate::color::{Hsl, PALETTE_MIN_T, Theme};
use crate::filters::KeyGroupFilter;
use crate::snapshot::{decode_snapshot_qmk_id, snapshot_code_label};

/// Reaches below which a keycode is neither painted nor ranked.
pub const MIN_SPEED_SAMPLE_COUNT: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeySpeedStat {
    pub avg_iki: f64,
    pub count: f64,
}

/// By keycode, in the order the pairs first reach each.
pub type KeycodeSpeeds = IndexMap<i64, KeySpeedStat>;

pub fn build_keycode_speed_map(entries: &[BigramEntry]) -> KeycodeSpeeds {
    let mut totals: IndexMap<i64, HistTotal> = IndexMap::new();
    for entry in entries {
        let Some((_, curr)) = parse_bigram_id(&entry.ngram_id) else { continue };
        totals.entry(curr).or_default().add(entry.count, &entry.hist);
    }
    totals
        .into_iter()
        .filter(|(_, t)| t.count >= MIN_SPEED_SAMPLE_COUNT)
        .filter_map(|(code, t)| {
            Some((code, KeySpeedStat { avg_iki: avg_iki_from_hist(&t.hist)?, count: t.count }))
        })
        .collect()
}

/// The averages spread from the palette's floor (lowest) to 1 (highest),
/// so that every one paints; all equal sit in the middle.
pub fn normalize_avg_intensity<'a, K: Clone + std::hash::Hash + Eq + 'a, V: 'a>(
    entries: impl IntoIterator<Item = (&'a K, &'a V)> + Clone,
    value_of: impl Fn(&V) -> f64,
) -> IndexMap<K, f64> {
    let (min, max) =
        entries.clone().into_iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), (_, v)| {
            let v = value_of(v);
            (if v < min { v } else { min }, if v > max { v } else { max })
        });
    let range = max - min;
    entries
        .into_iter()
        .map(|(key, value)| {
            let normalized = if range > 0.0 { (value_of(value) - min) / range } else { 0.5 };
            (key.clone(), PALETTE_MIN_T + (1.0 - PALETTE_MIN_T) * normalized)
        })
        .collect()
}

/// The fills of one layer's keys by their keycodes' reach interval, numbered
/// under `vial_protocol`.
pub fn build_speed_fill_by_pos<'a>(
    table: &KeycodeTable,
    layer_keycodes: &LayerKeycodes,
    positions: impl IntoIterator<Item = &'a String>,
    intensity_by_code: &IndexMap<i64, f64>,
    filter: KeyGroupFilter,
    theme: Theme,
    vial_protocol: Option<i32>,
) -> IndexMap<String, Hsl> {
    let table = table.with_protocol(vial_protocol);
    fill_by_pos(layer_keycodes, positions, filter, theme, |_, qmk_id| {
        intensity_by_code.get(&decode_snapshot_qmk_id(&table, qmk_id)?).copied()
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedRankingEntry {
    pub key_label: String,
    pub avg_iki: f64,
    pub count: f64,
}

/// Every qualifying keycode, slowest first. A code the snapshot does not name
/// is named under `vial_protocol`.
pub fn build_speed_ranking(
    table: &KeycodeTable,
    speeds: &KeycodeSpeeds,
    filter: KeyGroupFilter,
    limit: f64,
    vial_protocol: Option<i32>,
    qmk_by_code: Option<&QmkByCode>,
) -> Vec<SpeedRankingEntry> {
    let recorded = table.with_protocol(vial_protocol);
    let empty: HashMap<i64, String> = HashMap::new();
    let names = qmk_by_code.unwrap_or(&empty);
    let mut entries: Vec<SpeedRankingEntry> = speeds
        .iter()
        .filter_map(|(code, stat)| {
            let key_label = match names.get(code) {
                Some(qmk_id) => {
                    if filter != KeyGroupFilter::All && !filter.matches(keycode_group(qmk_id)) {
                        return None;
                    }
                    snapshot_code_label(table, qmk_id)
                }
                None => {
                    if filter != KeyGroupFilter::All
                        && !filter.matches(keycode_group(&recorded.serialize(*code)))
                    {
                        return None;
                    }
                    recorded.code_to_label(*code)
                }
            };
            Some(SpeedRankingEntry { key_label, avg_iki: stat.avg_iki, count: stat.count })
        })
        .collect();
    entries.sort_by(|a, b| js::compare(b.avg_iki, a.avg_iki));
    entries.truncate(limit.max(0.0) as usize);
    entries
}
