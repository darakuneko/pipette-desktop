// SPDX-License-Identifier: GPL-2.0-or-later
//! The Layout Comparison tab: how the same typing would fall on another
//! layout. `pipette-typing-analytics` computes the result
//! (`layout_comparison`); this reads it and lays it out.

use std::collections::{HashMap, HashSet};

use pipette_i18n::Catalog;
use pipette_js_json::Value;
use pipette_layout::ergonomics::{FINGER_LIST, HandType};
use pipette_stats::format::{format_percent_label, format_share_percent, format_signed_percent};
use pipette_stats::js;
use serde::Serialize;

use crate::chart::{Tooltip, TooltipRow};
use crate::color::{Color, Rgba, Token};
use crate::ergonomics::ROW_ORDER;
use crate::snapshot::SnapshotLayout;
use crate::text::{tr, tr_with};

/// The metrics the view and the CSV ask for.
pub const LAYOUT_COMPARISON_PHASE_1_METRICS: [&str; 4] = ["fingerLoad", "handBalance", "rowDist", "homeRow"];

/// The built-in layout, the identity every other one is relative to.
pub const BUILTIN_QWERTY_LAYOUT_ID: &str = "qwerty";
pub const BUILTIN_QWERTY_LAYOUT_NAME: &str = "QWERTY";

/// Shares are numbers of 0 to 1; a metric that was not asked for is empty.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetResult {
    pub layout_id: String,
    pub total_events: f64,
    pub skipped_events: f64,
    pub skip_rate: f64,
    /// By finger name.
    pub finger_load: Option<HashMap<String, f64>>,
    pub hand_balance: Option<(f64, f64)>,
    /// By row category name.
    pub row_dist: Option<HashMap<String, f64>>,
    pub home_row_stay: Option<f64>,
    /// Events by `"row,col"`.
    pub cell_counts: HashMap<String, f64>,
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

fn numbers(value: Option<&Value>) -> Option<HashMap<String, f64>> {
    let o = value.and_then(Value::as_object)?;
    Some(o.iter().filter_map(|(k, v)| Some((k.as_str()?.to_owned(), number(Some(v))?))).collect())
}

/// The targets of a computed result; the first is the source itself.
pub fn comparison_targets(result: &Value) -> Vec<TargetResult> {
    let Some(Value::Array(targets)) = result.as_object().and_then(|o| o.get("targets")) else {
        return Vec::new();
    };
    targets
        .iter()
        .filter_map(Value::as_object)
        .map(|t| {
            let hands = t.get("handBalance").and_then(Value::as_object);
            TargetResult {
                layout_id: t.get("layoutId").and_then(Value::as_str).unwrap_or_default().to_owned(),
                total_events: number(t.get("totalEvents")).unwrap_or(0.0),
                skipped_events: number(t.get("skippedEvents")).unwrap_or(0.0),
                skip_rate: number(t.get("skipRate")).unwrap_or(0.0),
                finger_load: numbers(t.get("fingerLoad")),
                hand_balance: hands
                    .map(|h| (number(h.get("left")).unwrap_or(0.0), number(h.get("right")).unwrap_or(0.0))),
                row_dist: numbers(t.get("rowDist")),
                home_row_stay: number(t.get("homeRowStay")),
                cell_counts: numbers(t.get("cellCounts")).unwrap_or_default(),
            }
        })
        .collect()
}

impl TargetResult {
    fn hand(&self, hand: HandType) -> Option<f64> {
        let (left, right) = self.hand_balance?;
        Some(if hand == HandType::Left { left } else { right })
    }
}

/// The column names: "current" for the source, then the layouts' names
/// (`name_of`, or the id).
pub fn column_labels(
    catalog: &Catalog,
    targets: &[TargetResult],
    name_of: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    targets
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if i == 0 {
                tr(catalog, "analyze.layoutComparison.headers.current")
            } else {
                name_of(&t.layout_id).unwrap_or_else(|| t.layout_id.clone())
            }
        })
        .collect()
}

/// The highest share of events that could not be placed; above this the page
/// warns.
pub const SKIP_RATE_WARNING_THRESHOLD: f64 = 0.05;

pub fn max_skip_rate(targets: &[TargetResult]) -> f64 {
    targets.iter().fold(0.0, |max, t| if t.skip_rate > max { t.skip_rate } else { max })
}

/// The footer warning for the two panes' skip rates; empty without one.
pub fn skip_warning(catalog: &Catalog, first: Option<f64>, second: Option<f64>, split: bool) -> String {
    let over = |p: Option<f64>| p.filter(|&p| p > SKIP_RATE_WARNING_THRESHOLD);
    let format = |p: f64| {
        tr_with(
            catalog,
            "analyze.layoutComparison.skipWarning",
            [("percent", format_share_percent(p).into())],
        )
    };
    match (over(first), over(second).filter(|_| split)) {
        (Some(a), Some(b)) => format!("A: {}  ·  B: {}", format(a), format(b)),
        (Some(a), None) if split => format!("A: {}", format(a)),
        (Some(a), None) => format(a),
        (None, Some(b)) => format!("B: {}", format(b)),
        (None, None) => String::new(),
    }
}

/// A section of the metric table: its title and rows of a label and a cell
/// per target.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MetricSection {
    pub title: String,
    pub rows: Vec<(String, Vec<String>)>,
}

pub fn metric_table(catalog: &Catalog, targets: &[TargetResult]) -> Vec<MetricSection> {
    let section = |key: &str, rows| MetricSection {
        title: tr(catalog, &format!("analyze.layoutComparison.metrics.{key}")),
        rows,
    };
    let row = |label: String, value: &dyn Fn(&TargetResult) -> Option<f64>| {
        (label, targets.iter().map(|t| format_percent_label(value(t))).collect::<Vec<_>>())
    };
    let shares =
        |map: &Option<HashMap<String, f64>>, key: &str| map.as_ref().and_then(|m| m.get(key).copied());
    let fingers = FINGER_LIST
        .iter()
        .map(|f| {
            let label = tr(catalog, &format!("analyze.ergonomics.finger.{}", f.as_str()));
            row(label, &|t| shares(&t.finger_load, f.as_str()))
        })
        .collect();
    let hands = [HandType::Left, HandType::Right]
        .into_iter()
        .map(|h| {
            let label = tr(catalog, &format!("analyze.ergonomics.hand.{}", h.as_str()));
            row(label, &|t| t.hand(h))
        })
        .collect();
    let row_name = |key: &str| tr(catalog, &format!("analyze.ergonomics.rowCategory.{key}"));
    let rows =
        ROW_ORDER.iter().map(|r| row(row_name(r.as_str()), &|t| shares(&t.row_dist, r.as_str()))).collect();
    vec![
        section("fingerLoad", fingers),
        section("handBalance", hands),
        section("rowDist", rows),
        section("homeRow", vec![row(row_name("home"), &|t| t.home_row_stay)]),
    ]
}

/// Differences below this are none.
const ZERO_EPSILON: f64 = 1e-6;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiffBar {
    pub finger: &'static str,
    pub label: String,
    /// Target minus current, a share.
    pub diff: f64,
    pub color: Color,
    pub tooltip: Tooltip,
}

/// The load each finger gains or loses.
pub fn finger_diff_bars(catalog: &Catalog, current: &TargetResult, target: &TargetResult) -> Vec<DiffBar> {
    let load = |t: &TargetResult, finger: &str| {
        t.finger_load.as_ref().and_then(|m| m.get(finger).copied()).unwrap_or(0.0)
    };
    FINGER_LIST
        .iter()
        .map(|f| {
            let finger = f.as_str();
            let label = tr(catalog, &format!("analyze.ergonomics.finger.{finger}"));
            let diff = load(target, finger) - load(current, finger);
            let token = if diff > ZERO_EPSILON {
                Token::Danger
            } else if diff < -ZERO_EPSILON {
                Token::Success
            } else {
                Token::ContentMuted
            };
            let tooltip = Tooltip {
                header: None,
                rows: vec![TooltipRow::new(label.clone(), format_signed_percent(diff))],
                footer: None,
            };
            DiffBar { finger, label, diff, color: Color::Token(token), tooltip }
        })
        .collect()
}

/// The tick label of the difference axis.
pub fn diff_tick_label(value: f64) -> String {
    format!("{}{}%", if value >= 0.0 { "+" } else { "" }, js::to_fixed(value * 100.0, 0))
}

const INCREASE: (u8, u8, u8) = (239, 68, 68);
const DECREASE: (u8, u8, u8) = (59, 130, 246);
const MIN_ALPHA: f64 = 0.15;
const ALPHA_RANGE: f64 = 0.7;

fn rgba((r, g, b): (u8, u8, u8), a: f64) -> Rgba {
    Rgba { r, g, b, a }
}

/// The legend swatches, decrease then increase.
pub fn heatmap_diff_legend() -> (Rgba, Rgba) {
    (rgba(DECREASE, MIN_ALPHA + ALPHA_RANGE), rgba(INCREASE, MIN_ALPHA + ALPHA_RANGE))
}

/// The keys whose share of events changes, red for more and blue for fewer;
/// stronger the closer to the largest change. Empty without events.
pub fn heatmap_diff_colors(
    current: &TargetResult,
    target: &TargetResult,
    layout: &SnapshotLayout,
) -> Vec<(String, Rgba)> {
    if current.total_events <= 0.0 && target.total_events <= 0.0 {
        return Vec::new();
    }
    let share = |t: &TargetResult, pos: &str| {
        if t.total_events > 0.0 {
            t.cell_counts.get(pos).copied().unwrap_or(0.0) / t.total_events
        } else {
            0.0
        }
    };
    let max = current
        .cell_counts
        .keys()
        .chain(target.cell_counts.keys())
        .fold(0.0, |max: f64, pos| max.max((share(target, pos) - share(current, pos)).abs()));
    let mut out: Vec<(String, Rgba)> = Vec::new();
    let mut painted: HashSet<String> = HashSet::new();
    for &(row, col) in &layout.cells {
        let pos = pipette_layout::pos_key(row, col);
        let known = current.cell_counts.contains_key(&pos) || target.cell_counts.contains_key(&pos);
        let diff = if known { share(target, &pos) - share(current, &pos) } else { 0.0 };
        if max <= ZERO_EPSILON || diff.abs() <= ZERO_EPSILON || !painted.insert(pos.clone()) {
            continue;
        }
        let intensity = (diff.abs() / max).min(1.0);
        let alpha = js::to_fixed(MIN_ALPHA + ALPHA_RANGE * intensity, 3).parse().unwrap_or(MIN_ALPHA);
        out.push((pos, rgba(if diff > 0.0 { INCREASE } else { DECREASE }, alpha)));
    }
    out
}

/// The layouts to pick from: the stored key labels in their order, then the
/// built-in one if it is not among them. The selector keeps a source it does
/// not know (`source`); the export's list leaves the source out instead.
pub fn layout_options(
    stored: &[(String, String)],
    source: Option<&str>,
    leave_source_out: bool,
) -> Vec<(String, String)> {
    let builtin = (BUILTIN_QWERTY_LAYOUT_ID.to_owned(), BUILTIN_QWERTY_LAYOUT_NAME.to_owned());
    let mut out: Vec<(String, String)> = Vec::new();
    for (id, name) in stored.iter().chain([&builtin]) {
        if out.iter().any(|(seen, _)| seen == id) || (leave_source_out && source == Some(id.as_str())) {
            continue;
        }
        out.push((id.clone(), name.clone()));
    }
    if !leave_source_out
        && let Some(source) = source.filter(|s| !s.is_empty())
        && !out.iter().any(|(id, _)| id == source)
    {
        out.push((source.to_owned(), source.to_owned()));
    }
    out
}
