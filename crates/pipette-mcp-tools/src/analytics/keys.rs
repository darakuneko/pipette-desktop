// SPDX-License-Identifier: GPL-2.0-or-later
//! The analytics over keys and fingers: the key heatmap, bigrams,
//! ergonomics, layer usage and the TAPPING_TERM estimate. Per-key data is
//! placed with the keymap snapshot recorded for the period, so its QMK ids
//! are the ones the counts were typed on.

use indexmap::IndexMap;
use pipette_analyze::bigram::{
    BigramEntry, FingerPair, aggregate_finger_pairs, parse_bigram_id, snapshot_finger_map,
};
use pipette_analyze::duration::sum_duration_totals;
use pipette_analyze::ergonomics::{
    HeatmapByCell, ROW_ORDER, aggregate_ergonomics, heatmap_by_cell, merge_layer_heatmaps,
};
use pipette_analyze::layer::{aggregate_layer_activations, aggregate_layer_keystrokes};
use pipette_analyze::profile::classify_sfb_from_pairs;
use pipette_analyze::snapshot::KeymapSnapshot;
use pipette_analyze::tapping_term::{
    analyze_tapping_term, select_tap_hold_duration_cells, select_tap_hold_matrix_cells,
    tap_hold_position_keys,
};
use pipette_keyboard_data::qmk_settings::{DEFAULT_TAPPING_TERM_MS, resolve_tapping_term};
use pipette_layout::ergonomics::{FINGER_LIST, HandType};
use pipette_typing_analytics::bigram_aggregate::aggregate_duration_totals;
use serde_json::{Map, Value, json};

use super::volume::top_bigrams;
use super::{Devices, Period, unfiltered};
use crate::args::{limit, optional_int};
use crate::json::{num, opt, round};
use crate::{McpTools, Result};

/// Keys listed per layer by default and at most.
const TOP_KEYS: i64 = 30;
const MAX_KEYS: i64 = 200;
/// Bigrams under this many samples are left out of the slowest list.
const SLOW_MIN_COUNT: f64 = 20.0;
const BIGRAMS_SHOWN: i64 = 20;
const BIGRAMS_MAX: i64 = 100;
const TAPPING_TERM_CAVEAT: &str = "This is an estimate from typing data, not a safety guarantee.";

/// The minute a time is in, and the one after it.
fn whole_minutes(from: f64, to: f64) -> (f64, f64) {
    ((from / 60_000.0).floor() * 60_000.0, (to / 60_000.0).ceil() * 60_000.0)
}

fn share(count: f64, total: f64) -> Value {
    round((total > 0.0).then(|| count / total), 4)
}

impl McpTools {
    /// The presses by position of each of `layers`.
    async fn heatmaps(&self, period: &Period, layers: Vec<u32>) -> Result<IndexMap<u32, HeatmapByCell>> {
        let (uid, devices) = (period.uid.clone(), period.devices);
        let (from, to) = whole_minutes(period.range.from_ms, period.range.to_ms);
        self.analytics(move |db, own| {
            let hash = devices.hash(own);
            let mut out = IndexMap::new();
            for layer in layers {
                let rows = db
                    .matrix_counts_in_range(&uid, hash, f64::from(layer), from, to, &unfiltered())
                    .map_err(|e| e.to_string())?;
                out.insert(layer, heatmap_by_cell(&rows));
            }
            Ok(out)
        })
        .await
    }

    pub(crate) async fn key_heatmap(&self, args: &Value) -> Result<Value> {
        let period = self.period(args, "30d")?;
        let only = optional_int(&period.args, "layer", 0, 31)?.and_then(|l| u32::try_from(l).ok());
        let limit = limit(&period.args, TOP_KEYS, MAX_KEYS)?;
        let snapshot = self.required_snapshot(&period).await?;
        let wanted = match only {
            Some(layer) => vec![layer],
            None => (0..u32::try_from(snapshot.keymap.len()).unwrap_or(u32::MAX)).collect(),
        };
        let by_layer = self.heatmaps(&period, wanted).await?;
        let mut layers = Vec::new();
        for (layer, cells) in by_layer {
            let mut keys: Vec<_> = cells.iter().filter(|(_, cell)| cell.total > 0.0).collect();
            keys.sort_by(|a, b| b.1.total.total_cmp(&a.1.total));
            let total: f64 = keys.iter().map(|(_, cell)| cell.total).sum();
            if only.is_none() && total <= 0.0 {
                continue;
            }
            let listed: Vec<Value> = keys
                .iter()
                .take(limit)
                .map(|(pos, cell)| {
                    let mut parts = pos.split(',').map(|n| n.parse::<f64>().unwrap_or(f64::NAN));
                    let (row, col) = (parts.next().unwrap_or(f64::NAN), parts.next().unwrap_or(f64::NAN));
                    let id = snapshot.qmk_id(f64::from(layer), row, col);
                    json!({
                        "row": num(row), "col": num(col), "keycode": id,
                        "count": num(cell.total), "tap": num(cell.tap), "hold": num(cell.hold),
                    })
                })
                .collect();
            layers
                .push(json!({ "layer": layer, "total": num(total), "keyCount": keys.len(), "keys": listed }));
        }
        Ok(period.describe(json!({ "layers": layers })))
    }

    async fn bigrams(&self, period: &Period) -> Result<(Vec<BigramEntry>, bool)> {
        let (uid, devices, range) = (period.uid.clone(), period.devices, period.range);
        self.analytics(move |db, own| top_bigrams(db, &uid, devices.hash(own), range.from_ms, range.to_ms))
            .await
    }

    pub(crate) async fn bigram_stats(&self, args: &Value) -> Result<Value> {
        let period = self.period(args, "30d")?;
        let limit = limit(&period.args, BIGRAMS_SHOWN, BIGRAMS_MAX)?;
        let (entries, truncated) = self.bigrams(&period).await?;
        let snapshot = self.keymap_snapshot(&period).await?;
        let overrides = self.finger_overrides(&period.uid)?;
        let table = self.keycode_table();
        let fingers = snapshot_finger_map(&table, snapshot.as_ref(), Some(&overrides));
        // The pairs' keycodes are numbers under the protocol the keymap was
        // recorded with.
        let table = snapshot.as_ref().map_or_else(|| table.clone(), |s| s.table(&table));
        let describe = |entry: &&BigramEntry| {
            let pair = parse_bigram_id(&entry.ngram_id);
            let finger = |code: i64| fingers.get(&code).map(|f| f.as_str());
            json!({
                "keys": pair.map(|(prev, curr)| [table.serialize(prev), table.serialize(curr)]),
                "fingers": pair.map(|(prev, curr)| [finger(prev), finger(curr)]),
                "count": num(entry.count),
                "avgIntervalMs": round(entry.avg_iki, 1),
            })
        };
        let most: Vec<Value> = entries.iter().take(limit).collect::<Vec<_>>().iter().map(describe).collect();
        let mut slowest: Vec<&BigramEntry> =
            entries.iter().filter(|e| e.count >= SLOW_MIN_COUNT && e.avg_iki.is_some()).collect();
        slowest.sort_by(|a, b| b.avg_iki.unwrap_or(0.0).total_cmp(&a.avg_iki.unwrap_or(0.0)));
        let slowest: Vec<Value> = slowest.iter().take(limit).map(describe).collect();
        Ok(period.describe(json!({
            "distinctPairsTruncated": truncated,
            "mostFrequent": most,
            "slowest": slowest,
        })))
    }

    pub(crate) async fn ergonomics(&self, args: &Value) -> Result<Value> {
        let period = self.period(args, "30d")?;
        let snapshot = self.required_snapshot(&period).await?;
        let overrides = self.finger_overrides(&period.uid)?;
        let (entries, _) = self.bigrams(&period).await?;
        let layers = (0..u32::try_from(snapshot.keymap.len()).unwrap_or(u32::MAX)).collect();
        let by_layer = self.heatmaps(&period, layers).await?;
        let counts =
            aggregate_ergonomics(&merge_layer_heatmaps(&by_layer), snapshot.keys(), Some(&overrides));
        let fingers = snapshot_finger_map(&self.keycode_table(), Some(&snapshot), Some(&overrides));
        let pairs = aggregate_finger_pairs(&entries, &fingers);
        let sfb = classify_sfb_from_pairs(&pairs);
        let mut same: Vec<(&str, f64)> = FINGER_LIST
            .iter()
            .map(|&f| (f.as_str(), pairs.get(&FingerPair(f, f)).map_or(0.0, |t| t.count)))
            .filter(|&(_, count)| count > 0.0)
            .collect();
        same.sort_by(|a, b| b.1.total_cmp(&a.1));
        let total = counts.total;
        let finger_share: Map<String, Value> = FINGER_LIST
            .iter()
            .map(|&f| (f.as_str().to_owned(), share(counts.finger.get(f), total)))
            .collect();
        let row_share: Map<String, Value> =
            ROW_ORDER.iter().map(|&r| (r.as_str().to_owned(), share(counts.row.get(r), total))).collect();
        Ok(period.describe(json!({
            "keystrokes": num(total),
            "fingerShare": finger_share,
            "handShare": {
                "left": share(counts.hand.get(HandType::Left), total),
                "right": share(counts.hand.get(HandType::Right), total),
            },
            "rowShare": row_share,
            "unmappedFingerShare": share(counts.unmapped_finger, total),
            "sameFingerBigrams": {
                "label": sfb.label,
                "rate": round(sfb.rate, 4),
                "count": num(sfb.sfb_count),
                "bigrams": num(sfb.total_count),
                "byFinger": same.iter()
                    .map(|&(finger, count)| json!({ "finger": finger, "count": num(count) }))
                    .collect::<Vec<_>>(),
            },
        })))
    }

    pub(crate) async fn layer_usage(&self, args: &Value) -> Result<Value> {
        let period = self.period(args, "30d")?;
        let (uid, devices, range) = (period.uid.clone(), period.devices, period.range);
        let (rows, cells) = self
            .analytics(move |db, own| {
                let hash = devices.hash(own);
                let (from, to) = (range.from_ms, range.to_ms);
                let text = |e: pipette_typing_analytics_db::Error| e.to_string();
                Ok((
                    db.layer_usage(&uid, hash, from, to, &unfiltered()).map_err(text)?,
                    db.matrix_cells(&uid, hash, from, to, &unfiltered()).map_err(text)?,
                ))
            })
            .await?;
        let snapshot: Option<KeymapSnapshot> = self.keymap_snapshot(&period).await?;
        let settings = self.settings(&period.uid)?;
        let keystrokes = aggregate_layer_keystrokes(&rows);
        let activations = snapshot.as_ref().map(|s| aggregate_layer_activations(&cells, s, None));
        let seen = keystrokes.keys().chain(activations.iter().flat_map(|a| a.keys()));
        let count = seen
            .map(|&layer| layer + 1)
            .chain(snapshot.as_ref().map(|s| u32::try_from(s.layers).unwrap_or_default()))
            .max()
            .unwrap_or(0);
        let names = match settings.get("layerNames") {
            Some(pipette_js_json::Value::Array(names)) => names.clone(),
            _ => Vec::new(),
        };
        let layers: Vec<Value> = (0..count)
            .map(|layer| {
                let name = names.get(layer as usize).and_then(pipette_js_json::Value::as_str);
                json!({
                    "layer": layer,
                    "name": name.filter(|n| !n.is_empty()),
                    "keystrokes": num(keystrokes.get(&layer).copied().unwrap_or(0.0)),
                    // Presses of keys that switch to this layer (MO, LT held,
                    // TG, …); null without a recorded keymap to tell which
                    // keys those are.
                    "activations": opt(activations.as_ref().map(|a| a.get(&layer).copied().unwrap_or(0.0))),
                })
            })
            .collect();
        Ok(period.describe(json!({ "layers": layers })))
    }

    pub(crate) async fn tapping_term_analysis(&self, args: &Value) -> Result<Value> {
        // As the Analyze card: durations are read for this computer only.
        let mut period = self.period(args, "30d")?;
        period.devices = Devices::Own;
        let snapshot = self.required_snapshot(&period).await?;
        let (uid, range) = (period.uid.clone(), period.range);
        let (durations, cells) = self
            .analytics(move |db, own| {
                let (from, to) = (range.from_ms, range.to_ms);
                let text = |e: pipette_typing_analytics_db::Error| e.to_string();
                Ok((
                    db.matrix_duration_cells(&uid, Some(own), from, to, &unfiltered()).map_err(text)?,
                    db.matrix_cells(&uid, Some(own), from, to, &unfiltered()).map_err(text)?,
                ))
            })
            .await?;
        let positions = tap_hold_position_keys(&self.keycode_table(), &snapshot);
        let durations = aggregate_duration_totals(&durations);
        let totals = sum_duration_totals(select_tap_hold_duration_cells(&positions, &durations));
        let (tap, hold) = select_tap_hold_matrix_cells(&positions, &cells)
            .iter()
            .fold((0.0, 0.0), |(tap, hold), cell| (tap + cell.tap, hold + cell.hold));
        let values = self.shown().filter(|s| s.uid == period.uid);
        let (term, reported) = values.map_or((DEFAULT_TAPPING_TERM_MS, false), |s| {
            let term = resolve_tapping_term(Some(&s.keyboard.data.qmk_settings_values));
            (term.term_ms, term.reported)
        });
        let advice = analyze_tapping_term(&totals.hist, f64::from(term));
        let range_of = |r: Option<pipette_analyze::tapping_term::PercentileRangeMs>| {
            r.map(|r| json!({ "lo": num(r.lo), "hi": num(r.hi) }))
        };
        Ok(period.describe(json!({
            "caveat": TAPPING_TERM_CAVEAT,
            // false: the keyboard's keymap is not shown or it does not report
            // TAPPING_TERM, and QMK's default was assumed.
            "currentTermReported": reported,
            "tapHoldKeys": positions.len(),
            "durationSamples": num(totals.samples),
            "tapPresses": num(tap),
            "holdPresses": num(hold),
            "verdict": advice.verdict,
            "unknownReason": advice.unknown_reason,
            "tapP95Range": range_of(advice.tap_p95_range),
            "holdP5Range": range_of(advice.hold_p5_range),
            "currentMs": num(advice.current_ms),
            "suggestedMs": opt(advice.suggested_ms),
        })))
    }
}
