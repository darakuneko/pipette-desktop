// SPDX-License-Identifier: GPL-2.0-or-later
//! Loading the recorded calls, turning their arguments into the crate's
//! types and comparing results.

#![allow(dead_code, clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::LazyLock;

use indexmap::IndexMap;
use pipette_analyze::bigram::{BigramEntry, HistTotal, KeycodeFingers};
use pipette_analyze::ergonomics::{HeatCell, HeatmapByCell};
use pipette_analyze::filters::FingerAssignments;
use pipette_analyze::snapshot::{KeymapSnapshot, SnapshotLayout};
use pipette_i18n::Catalog;
use pipette_keycodes::{CustomKeycode, KeyboardContext, KeycodeTable};
use pipette_layout::ergonomics::FingerType;
use pipette_stats::{LocalZone, RangeMs};
use pipette_typing_analytics::bigram_aggregate::DurationTotal;
use pipette_typing_analytics_db::{
    BksMinuteRow, DailySummary, LayerUsageRow, LongestSession, MatrixCellDailyRow, MatrixCellRow,
    MinuteStatsRow, NamedTotals, PeakAt, PeakDay, PeakRecords, RolloverMinuteRow, SessionRow,
};
use serde::Serialize;
use serde_json::{Map, Value, json};

pub mod view;

/// A recorded call.
pub struct Call {
    pub module: String,
    pub function: String,
    pub zone: LocalZone,
    pub table: KeycodeTable,
    pub args: Vec<Value>,
    pub raw_args: Value,
    pub result: Value,
}

impl Call {
    pub fn arg(&self, index: usize) -> &Value {
        self.args.get(index).unwrap_or(&Value::Null)
    }

    /// The arguments of a record whose arguments are one object.
    pub fn arg_object(&self) -> &Value {
        &self.raw_args
    }

    pub fn context(&self) -> String {
        format!("{}.{} {}", self.module, self.function, self.raw_args)
    }
}

/// The English the recorded texts were made from (the copy of pipette-i18n's
/// tests), which a change of english.json leaves as it is.
pub fn catalog() -> Catalog {
    let english = include_str!("../../../pipette-i18n/tests/fixtures/english.json");
    Catalog::english().with_base(&pipette_js_json::parse(english).unwrap())
}

pub fn read(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A table takes over half a megabyte, so the calls share it: one build for
/// the calls without a keyboard, one per recorded keyboard otherwise.
static NO_KEYBOARD: LazyLock<KeycodeTable> = LazyLock::new(|| KeycodeTable::new(6));

fn keyboard_table(keyboard: &Value) -> KeycodeTable {
    if keyboard.is_null() {
        return NO_KEYBOARD.clone();
    }
    let count = |key: &str| keyboard[key].as_u64().unwrap() as u32;
    let custom: Option<Vec<CustomKeycode>> = keyboard["customKeycodes"].as_array().map(|items| {
        items
            .iter()
            .map(|c| CustomKeycode {
                name: c["name"].as_str().map(str::to_owned),
                title: c["title"].as_str().map(str::to_owned),
                short_name: c["shortName"].as_str().map(str::to_owned),
            })
            .collect()
    });
    let context = KeyboardContext {
        vial_protocol: keyboard["vialProtocol"].as_i64().unwrap() as i32,
        layers: count("layers"),
        macro_count: count("macroCount"),
        tap_dance_count: count("tapDanceCount"),
        custom_keycodes: custom,
        midi: keyboard["midi"].as_str().unwrap_or_default().to_owned(),
        supported_features: keyboard["supportedFeatures"]["$set"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default(),
    };
    KeycodeTable::for_keyboard(&context).unwrap()
}

pub fn calls(module: &str) -> Vec<Call> {
    let mut tables: HashMap<String, KeycodeTable> = HashMap::new();
    list(&read(module))
        .iter()
        .map(|e| {
            let zone = e["tz"].as_str().filter(|z| !z.is_empty()).unwrap_or("Asia/Tokyo");
            let protocol = e["protocol"].as_i64().unwrap() as i32;
            Call {
                module: text(&e["module"]).to_owned(),
                function: text(&e["fn"]).to_owned(),
                zone: LocalZone::named(zone).unwrap(),
                table: tables
                    .entry(e["keyboard"].to_string())
                    .or_insert_with(|| keyboard_table(&e["keyboard"]))
                    .with_protocol(Some(protocol)),
                args: e["args"].as_array().cloned().unwrap_or_default(),
                raw_args: e["args"].clone(),
                result: e["result"].clone(),
            }
        })
        .collect()
}

pub fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The entries of a recorded `Map`, or of a plain object.
pub fn entries(value: &Value) -> Vec<(Value, Value)> {
    if let Some(map) = value.get("$map") {
        return list(map).iter().map(|p| (p[0].clone(), p[1].clone())).collect();
    }
    value
        .as_object()
        .map(|o| o.iter().map(|(k, v)| (Value::from(k.as_str()), v.clone())).collect())
        .unwrap_or_default()
}

pub fn set_items(value: &Value) -> &[Value] {
    list(&value["$set"])
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("not text: {value}"))
}

pub fn opt_text(value: &Value) -> Option<&str> {
    value.as_str()
}

pub fn texts(value: &Value) -> Vec<String> {
    list(value).iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()
}

pub fn num(value: &Value) -> f64 {
    opt_num(value).unwrap_or_else(|| panic!("not a number: {value}"))
}

pub fn opt_num(value: &Value) -> Option<f64> {
    match value.get("$num").and_then(Value::as_str) {
        Some("NaN") => Some(f64::NAN),
        Some("Infinity") => Some(f64::INFINITY),
        Some("-Infinity") => Some(f64::NEG_INFINITY),
        _ => value.as_f64(),
    }
}

pub fn or_zero(value: &Value) -> f64 {
    opt_num(value).unwrap_or(0.0)
}

pub fn js(value: &Value) -> pipette_js_json::Value {
    pipette_js_json::parse(&value.to_string()).unwrap()
}

pub fn from_js(value: &pipette_js_json::Value) -> Value {
    serde_json::from_str(&pipette_js_json::stringify(value)).unwrap()
}

pub fn range(value: &Value) -> RangeMs {
    RangeMs::new(num(&value["fromMs"]), num(&value["toMs"]))
}

pub fn minute_row(v: &Value) -> MinuteStatsRow {
    let o = |key: &str| opt_num(&v[key]);
    MinuteStatsRow {
        minute_ms: num(&v["minuteMs"]),
        keystrokes: num(&v["keystrokes"]),
        active_ms: num(&v["activeMs"]),
        interval_min_ms: o("intervalMinMs"),
        interval_p25_ms: o("intervalP25Ms"),
        interval_p50_ms: o("intervalP50Ms"),
        interval_p75_ms: o("intervalP75Ms"),
        interval_max_ms: o("intervalMaxMs"),
        poll_p50_ms: o("pollP50Ms"),
        poll_p95_ms: o("pollP95Ms"),
    }
}

pub fn minute_rows(v: &Value) -> Vec<MinuteStatsRow> {
    list(v).iter().map(minute_row).collect()
}

pub fn daily_rows(v: &Value) -> Vec<DailySummary> {
    list(v)
        .iter()
        .map(|r| DailySummary {
            date: r["date"].as_str().map(str::to_owned),
            keystrokes: num(&r["keystrokes"]),
            active_ms: or_zero(&r["activeMs"]),
        })
        .collect()
}

pub fn session_rows(v: &Value) -> Vec<SessionRow> {
    list(v)
        .iter()
        .map(|r| SessionRow {
            id: r["id"].as_str().unwrap_or_default().to_owned(),
            start_ms: num(&r["startMs"]),
            end_ms: num(&r["endMs"]),
        })
        .collect()
}

pub fn bks_rows(v: &Value) -> Vec<BksMinuteRow> {
    list(v)
        .iter()
        .map(|r| BksMinuteRow { minute_ms: num(&r["minuteMs"]), backspace_count: num(&r["backspaceCount"]) })
        .collect()
}

pub fn rollover_rows(v: &Value) -> Vec<RolloverMinuteRow> {
    list(v)
        .iter()
        .map(|r| RolloverMinuteRow { minute_ts: num(&r["minuteTs"]), oc: num(&r["oc"]), on: num(&r["on"]) })
        .collect()
}

pub fn matrix_rows(v: &Value) -> Vec<MatrixCellRow> {
    list(v)
        .iter()
        .map(|r| MatrixCellRow {
            layer: num(&r["layer"]),
            row: num(&r["row"]),
            col: num(&r["col"]),
            count: num(&r["count"]),
            tap: num(&r["tap"]),
            hold: num(&r["hold"]),
        })
        .collect()
}

pub fn by_day_rows(v: &Value) -> Vec<MatrixCellDailyRow> {
    list(v)
        .iter()
        .map(|r| MatrixCellDailyRow {
            day_ms: num(&r["dayMs"]),
            layer: num(&r["layer"]),
            row: num(&r["row"]),
            col: num(&r["col"]),
            count: num(&r["count"]),
            tap: num(&r["tap"]),
            hold: num(&r["hold"]),
        })
        .collect()
}

pub fn layer_usage_rows(v: &Value) -> Vec<LayerUsageRow> {
    list(v)
        .iter()
        .map(|r| LayerUsageRow { layer: num(&r["layer"]), keystrokes: num(&r["keystrokes"]) })
        .collect()
}

pub fn named_totals(v: &Value) -> Vec<NamedTotals> {
    list(v)
        .iter()
        .map(|r| NamedTotals {
            name: text(&r["name"]).to_owned(),
            keystrokes: num(&r["keystrokes"]),
            active_ms: num(&r["activeMs"]),
        })
        .collect()
}

pub fn peak_records(v: &Value) -> Option<PeakRecords> {
    v.as_object()?;
    let at = |v: &Value| v.is_object().then(|| PeakAt { value: num(&v["value"]), at_ms: num(&v["atMs"]) });
    let day = &v["peakKeystrokesPerDay"];
    let session = &v["longestSession"];
    Some(PeakRecords {
        peak_wpm: at(&v["peakWpm"]),
        lowest_wpm: at(&v["lowestWpm"]),
        peak_keystrokes_per_min: at(&v["peakKeystrokesPerMin"]),
        peak_keystrokes_per_day: day
            .is_object()
            .then(|| PeakDay { value: num(&day["value"]), day: day["day"].as_str().map(str::to_owned) }),
        longest_session: session.is_object().then(|| LongestSession {
            duration_ms: num(&session["durationMs"]),
            started_at_ms: num(&session["startedAtMs"]),
        }),
    })
}

pub fn hist(v: &Value) -> [f64; 8] {
    std::array::from_fn(|i| list(v).get(i).map_or(0.0, or_zero))
}

pub fn hist_total(v: &Value) -> HistTotal {
    HistTotal { count: num(&v["count"]), hist: hist(&v["hist"]) }
}

pub fn duration_totals(v: &Value) -> Vec<DurationTotal> {
    list(v)
        .iter()
        .map(|c| DurationTotal {
            row: num(&c["row"]),
            col: num(&c["col"]),
            layer: num(&c["layer"]),
            count: num(&c["durationSamples"]),
            hist: hist(&c["hist"]),
            sum: num(&c["sum"]),
            sum_sq: num(&c["sumSq"]),
        })
        .collect()
}

/// A duration cell with the property names of the recordings.
pub fn duration_value(c: &DurationTotal) -> Value {
    json!({
        "row": c.row, "col": c.col, "layer": c.layer,
        "durationSamples": c.count, "hist": c.hist, "sum": c.sum, "sumSq": c.sum_sq,
    })
}

pub fn bigram_entry(v: &Value) -> BigramEntry {
    BigramEntry::from_value(&js(v)).unwrap()
}

pub fn bigram_entries(v: &Value) -> Vec<BigramEntry> {
    list(v).iter().map(bigram_entry).collect()
}

pub fn finger(v: &Value) -> FingerType {
    FingerType::from_name(text(v)).unwrap()
}

pub fn fingers(v: &Value) -> KeycodeFingers {
    entries(v).iter().map(|(k, f)| (k.as_i64().unwrap(), finger(f))).collect()
}

pub fn assignments(v: &Value) -> Option<FingerAssignments> {
    v.as_object().map(|o| o.iter().map(|(k, f)| (k.clone(), finger(f))).collect())
}

pub fn heat_cells(v: &Value) -> HeatmapByCell {
    entries(v)
        .iter()
        .map(|(pos, c)| {
            let cell = HeatCell { total: num(&c["total"]), tap: num(&c["tap"]), hold: num(&c["hold"]) };
            (text(pos).to_owned(), cell)
        })
        .collect()
}

pub fn layer_cells(v: &Value) -> IndexMap<u32, HeatmapByCell> {
    entries(v).iter().map(|(l, c)| (l.as_u64().unwrap() as u32, heat_cells(c))).collect()
}

pub fn snapshot(v: &Value) -> Option<KeymapSnapshot> {
    KeymapSnapshot::from_value(&js(v))
}

/// The layout of recorded `KleKey`s.
pub fn layout(keys: &Value) -> SnapshotLayout {
    snapshot(&json!({"layout": {"keys": keys}})).unwrap().layout.unwrap()
}

/// The object with only `keys`.
pub fn pick(value: &Value, keys: &[&str]) -> Value {
    let mut out = Map::new();
    for &key in keys {
        out.insert(key.to_owned(), value[key].clone());
    }
    out.into()
}

/// The recorded tags as the crate's results serialize: maps as objects, sets
/// as arrays and non-finite numbers as `null`.
pub fn untagged(value: &Value) -> Value {
    if value.get("$num").is_some() {
        return Value::Null;
    }
    if let Some(map) = value.get("$map") {
        let object: Map<String, Value> = list(map)
            .iter()
            .map(|p| {
                let key = p[0].as_str().map_or_else(|| p[0].to_string(), str::to_owned);
                (key, untagged(&p[1]))
            })
            .collect();
        return object.into();
    }
    if let Some(set) = value.get("$set") {
        return untagged(set);
    }
    match value {
        Value::Array(items) => items.iter().map(untagged).collect(),
        Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), untagged(v))).collect::<Map<_, _>>().into(),
        other => other.clone(),
    }
}

/// Cuts a long message at a character boundary.
fn shorten(text: &mut String, mut length: usize) {
    if length < text.len() {
        while !text.is_char_boundary(length) {
            length -= 1;
        }
        text.truncate(length);
    }
}

/// Where `actual` first differs from `expected`. Numbers compare as f64 and
/// a property that is absent equals `null`.
pub fn difference(expected: &Value, actual: &Value, at: &str) -> Option<String> {
    match (expected, actual) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64() != b.as_f64()).then(|| format!("{at}: {a} != {b}"))
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!("{at}: length {} != {}\n{expected}\n{actual}", a.len(), b.len()));
            }
            a.iter().zip(b).enumerate().find_map(|(i, (a, b))| difference(a, b, &format!("{at}[{i}]")))
        }
        (Value::Object(a), Value::Object(b)) => a.keys().chain(b.keys()).find_map(|key| {
            let get = |o: &Map<String, Value>| o.get(key).cloned().unwrap_or(Value::Null);
            difference(&get(a), &get(b), &format!("{at}.{key}"))
        }),
        _ => (expected != actual).then(|| format!("{at}: {expected} != {actual}")),
    }
}

#[track_caller]
pub fn check(expected: &Value, actual: impl Serialize, context: impl std::fmt::Display) {
    let actual = json!(actual);
    if let Some(found) = difference(&untagged(expected), &actual, "$") {
        let mut context = context.to_string();
        shorten(&mut context, 1500);
        panic!("{context}\n{found}");
    }
}

/// Runs `run` over every call of the modules; it must know every function.
pub fn replay(modules: &[&str], run: impl Fn(&Call) -> Option<Value>) {
    let mut failures = Vec::new();
    for module in modules {
        for call in calls(module) {
            let replayed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&call)));
            let actual = match replayed {
                Ok(actual) => {
                    actual.unwrap_or_else(|| panic!("no replay for {}.{}", call.module, call.function))
                }
                Err(panic) => {
                    let mut context = call.context();
                    shorten(&mut context, 900);
                    eprintln!("replay of {context}");
                    std::panic::resume_unwind(panic)
                }
            };
            if let Some(found) = difference(&untagged(&call.result), &actual, "$") {
                let mut context = call.context();
                shorten(&mut context, 600);
                let mut found = found;
                shorten(&mut found, 800);
                failures.push(format!("{context}\n  {found}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures, first:\n{}",
        failures.len(),
        failures[..failures.len().min(8)].join("\n")
    );
}
