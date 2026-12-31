// SPDX-License-Identifier: GPL-2.0-or-later
//! `compare_layouts`: the recorded typing placed on a candidate base layer,
//! with the Layout Comparison metrics
//! (`pipette_typing_analytics::layout_comparison`).
//!
//! That comparison takes character layouts, not keymaps: each recorded
//! press's keycode gives a character through the source layout, and the target
//! layout's keycode for that character is found where the snapshot's base
//! layer has it. A candidate keymap is turned into such a target layout: the
//! snapshot keycode at each position types the character of the candidate's
//! keycode there, and every other keycode types nothing, so each character
//! resolves to exactly the position the candidate puts it on.

use std::collections::HashMap;

use indexmap::IndexMap;
use pipette_analyze::snapshot::KeymapSnapshot;
use pipette_js_json::{Object, Value as Js};
use pipette_keycodes::{KeycodeTable, forward_map};
use pipette_typing_analytics::queries::{Context, Query};
use serde_json::{Map, Value, json};

use crate::args::{Args, integer};
use crate::json::{from_js, round, to_js};
use crate::{McpTools, Result};

const MAX_CHANGES: usize = 512;
const METRICS: [&str; 4] = ["fingerLoad", "handBalance", "rowDist", "homeRow"];

struct Change {
    row: usize,
    col: usize,
    keycode: String,
}

fn parse_changes(args: &Args, snapshot: &KeymapSnapshot, table: &KeycodeTable) -> Result<Vec<Change>> {
    let raw =
        args.get("changes").and_then(Value::as_array).filter(|a| !a.is_empty() && a.len() <= MAX_CHANGES);
    let raw =
        raw.ok_or_else(|| format!("changes must be a list of 1 to {MAX_CHANGES} {{row, col, keycode}}"))?;
    let (rows, cols) = (snapshot.rows, snapshot.cols);
    raw.iter()
        .enumerate()
        .map(|(i, entry)| {
            let cell = |name: &str, below: usize| {
                let n = entry.get(name).filter(|v| v.is_number()).and_then(integer)?;
                (n >= 0.0 && n < below as f64).then_some(n as usize)
            };
            let (Some(row), Some(col)) = (cell("row", rows), cell("col", cols)) else {
                return Err(format!("changes[{i}]: row and col must be inside the {rows}x{cols} matrix"));
            };
            let keycode = entry.get("keycode").and_then(Value::as_str);
            let keycode = keycode
                .filter(|id| table.find_inner_keycode(id).is_some())
                .ok_or_else(|| format!("changes[{i}]: keycode must be a QMK id such as KC_A"))?;
            Ok(Change { row, col, keycode: keycode.to_owned() })
        })
        .collect()
}

/// The target layout map of `changes` over the snapshot's base layer. Refused
/// for a candidate that map cannot represent: a change at a position whose
/// recorded keycode types no character, a change at any position of a keycode
/// the base layer has more than once (only its first position is placed, so
/// the others could not keep typing it), and a candidate that leaves one
/// character at two positions.
fn candidate_map(
    snapshot: &KeymapSnapshot,
    table: &KeycodeTable,
    changes: &[Change],
) -> Result<IndexMap<String, String>> {
    let table = snapshot.table(table);
    let base = forward_map(&IndexMap::new());
    let mut map: IndexMap<String, String> = base.keys().map(|id| (id.clone(), String::new())).collect();
    let changed: HashMap<(usize, usize), &str> =
        changes.iter().map(|c| ((c.row, c.col), c.keycode.as_str())).collect();
    let layer = snapshot.keymap.first().map(Vec::as_slice).unwrap_or_default();
    let inner = |id: &str| table.find_inner_keycode(id).map(|k| k.qmk_id.to_string());
    let cells = || {
        layer
            .iter()
            .enumerate()
            .flat_map(|(row, cols)| cols.iter().enumerate().map(move |(col, id)| ((row, col), id)))
    };
    let mut positions: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
    for (pos, recorded) in cells() {
        if let Some(source) = inner(recorded) {
            positions.entry(source).or_default().push(pos);
        }
    }
    let at = |(row, col): (usize, usize)| format!("({row},{col})");
    let mut placed: HashMap<String, (usize, usize)> = HashMap::new();
    let mut typed: HashMap<String, (usize, usize)> = HashMap::new();
    let mut errors = Vec::new();
    for (pos, recorded) in cells() {
        let candidate = changed.get(&pos).copied();
        let source = inner(recorded).filter(|id| base.get(id).is_some_and(|e| !e.base.is_empty()));
        let Some(source) = source else {
            if candidate.is_some() {
                errors.push(format!("{} records {recorded}, which types no character", at(pos)));
            }
            continue;
        };
        // The resolver finds a keycode at its first position only.
        if let Some(&first) = placed.get(&source) {
            if candidate.is_some() {
                errors.push(format!("{} repeats {source}, first at {}", at(pos), at(first)));
            }
            continue;
        }
        placed.insert(source.clone(), pos);
        let repeats = positions.get(&source).map(Vec::as_slice).unwrap_or_default();
        if candidate.is_some() && repeats.len() > 1 {
            let others: Vec<String> = repeats.iter().skip(1).map(|&p| at(p)).collect();
            errors.push(format!("{} has {source}, which is also at {}", at(pos), others.join(", ")));
            continue;
        }
        let character = inner(candidate.unwrap_or(recorded))
            .and_then(|id| base.get(&id).map(|e| e.base.clone()))
            .unwrap_or_default();
        map.insert(source, character.clone());
        if character.is_empty() {
            continue;
        }
        if let Some(&other) = typed.get(&character) {
            errors.push(format!("{} and {} both type {}", at(other), at(pos), Value::from(character)));
        } else {
            typed.insert(character, pos);
        }
    }
    if errors.is_empty() {
        Ok(map)
    } else {
        Err(format!("changes cannot be compared (positions are row,col): {}", errors.join("; ")))
    }
}

fn summarize(target: Option<&Value>) -> Value {
    let Some(target) = target.filter(|t| !t.is_null()) else { return Value::Null };
    let number = |key: &str| round(target.get(key).and_then(Value::as_f64), 4);
    let all = |key: &str| {
        target.get(key).and_then(Value::as_object).map(|shares| {
            shares.iter().map(|(k, v)| (k.clone(), round(v.as_f64(), 4))).collect::<Map<_, _>>()
        })
    };
    json!({
        "placedKeystrokes": target.get("totalEvents"),
        "skipRate": number("skipRate"),
        "fingerLoad": all("fingerLoad"),
        "handBalance": all("handBalance"),
        "rowDistribution": all("rowDist"),
        "homeRowStay": number("homeRowStay"),
    })
}

fn text_object<'a>(map: impl IntoIterator<Item = (&'a str, Js)>) -> Js {
    Js::Object(map.into_iter().collect::<Object>())
}

impl McpTools {
    pub(crate) async fn compare_layouts(&self, args: &Value) -> Result<Value> {
        let period = self.period(args, "30d")?;
        let snapshot = self.required_snapshot(&period).await?;
        let overrides = self.finger_overrides(&period.uid)?;
        let table = self.keycode_table();
        let changes = parse_changes(&period.args, &snapshot, &table)?;
        let candidate = candidate_map(&snapshot, &table, &changes)?;
        let layout = |id: &str, map: Js| text_object([("id", Js::from(id)), ("map", map)]);
        let source = layout("current", Js::Object(Object::new()));
        let candidate = candidate.iter().map(|(k, v)| (k.as_str(), Js::from(v.as_str())));
        let candidate = layout("candidate", text_object(candidate));
        let overrides = overrides.iter().map(|(pos, f)| (pos.as_str(), Js::from(f.as_str())));
        let options = text_object([
            ("source", source.clone()),
            ("targets", Js::Array(vec![source, candidate])),
            ("metrics", Js::Array(METRICS.iter().map(|&m| Js::from(m)).collect())),
            ("fingerOverrides", text_object(overrides)),
        ]);
        let query = [
            to_js(&Value::from(period.uid.clone())),
            Js::Number(period.range.from_ms),
            Js::Number(period.range.to_ms),
            Js::from(period.devices.name()),
            options,
        ];
        let user_data = self.services.analytics.user_data().to_path_buf();
        let result = self
            .analytics(move |db, own| {
                let cx = Context {
                    db,
                    user_data: &user_data,
                    own_hash: own,
                    os_platform: "",
                    os_release: "",
                    recorder: None,
                };
                Query::GetLayoutComparisonForRange.answer(&query, &cx).map_err(|e| e.to_string())
            })
            .await?;
        let result = pipette_js_json::parse(&result).map(|v| from_js(&v)).map_err(|e| e.to_string())?;
        if result.is_null() {
            return Err("No keymap was recorded for this keyboard in the range.".into());
        }
        let targets = result.get("targets");
        // Only base-layer (layer 0) typing is placed; the candidate is the
        // recorded base layer with `changes` applied.
        Ok(period.describe(json!({
            "current": summarize(targets.and_then(|t| t.get(0))),
            "candidate": summarize(targets.and_then(|t| t.get(1))),
        })))
    }
}
