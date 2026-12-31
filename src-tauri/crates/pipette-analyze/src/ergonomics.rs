// SPDX-License-Identifier: GPL-2.0-or-later
//! The Ergonomics tab's snapshot view: the heatmap folded into fingers,
//! hands and rows.

use indexmap::IndexMap;
use pipette_i18n::Catalog;
use pipette_layout::ergonomics::{
    ErgonomicsMeta, FINGER_LIST, FingerType, HandType, RowCategory, build_ergonomics_by_pos,
    build_ergonomics_context, estimate_ergonomics_with_context,
};
use pipette_layout::{KleKey, pos_key};
use pipette_stats::locale::{self, Locale};
use pipette_typing_analytics_db::MatrixCounts;
use serde::Serialize;

use crate::chart::{Axis, Tooltip, TooltipRow};
use crate::color::{Color, Hsl, Theme, Token, finger_color};
use crate::filters::FingerAssignments;
use crate::text::tr;

/// The keystrokes a learning curve bucket needs to count toward the trend.
pub const DEFAULT_LEARNING_MIN_SAMPLE: f64 = 1000.0;

/// The rows in board order.
pub const ROW_ORDER: [RowCategory; 6] = [
    RowCategory::Function,
    RowCategory::Number,
    RowCategory::Top,
    RowCategory::Home,
    RowCategory::Bottom,
    RowCategory::Thumb,
];

/// Presses of one position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct HeatCell {
    pub total: f64,
    pub tap: f64,
    pub hold: f64,
}

/// `TypingHeatmapByCell`: presses by `"row,col"`.
pub type HeatmapByCell = IndexMap<String, HeatCell>;

/// The heatmap of the rows a query answers for one layer.
pub fn heatmap_by_cell(rows: &[MatrixCounts]) -> HeatmapByCell {
    rows.iter()
        .map(|r| {
            let cell = HeatCell { total: r.total, tap: r.tap, hold: r.hold };
            (pipette_layout::pos_key(r.row, r.col), cell)
        })
        .collect()
}

pub(crate) fn add_cells<'a>(
    into: &mut HeatmapByCell,
    cells: impl IntoIterator<Item = (&'a String, &'a HeatCell)>,
) {
    for (pos, c) in cells {
        let entry = into.entry(pos.clone()).or_default();
        entry.total += c.total;
        entry.tap += c.tap;
        entry.hold += c.hold;
    }
}

/// Every layer's presses by position, lowest layer first.
pub fn merge_layer_heatmaps(layers: &IndexMap<u32, HeatmapByCell>) -> HeatmapByCell {
    let mut order: Vec<&u32> = layers.keys().collect();
    order.sort();
    let mut out = HeatmapByCell::new();
    for layer in order {
        if let Some(cells) = layers.get(layer) {
            add_cells(&mut out, cells);
        }
    }
    out
}

fn finger_index(finger: FingerType) -> usize {
    FINGER_LIST.iter().position(|&f| f == finger).unwrap_or(0)
}

/// Keystrokes by finger, in the order of [`FINGER_LIST`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FingerCounts(pub [f64; 10]);

impl FingerCounts {
    pub fn get(&self, finger: FingerType) -> f64 {
        self.0[finger_index(finger)]
    }

    pub fn add(&mut self, finger: FingerType, count: f64) {
        self.0[finger_index(finger)] += count;
    }
}

impl Serialize for FingerCounts {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(FINGER_LIST.iter().map(|&f| (f.as_str(), self.get(f))))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct HandCounts {
    pub left: f64,
    pub right: f64,
}

impl HandCounts {
    pub fn get(&self, hand: HandType) -> f64 {
        match hand {
            HandType::Left => self.left,
            HandType::Right => self.right,
        }
    }

    pub fn add(&mut self, hand: HandType, count: f64) {
        match hand {
            HandType::Left => self.left += count,
            HandType::Right => self.right += count,
        }
    }
}

/// Keystrokes by row category.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RowCounts(pub [f64; 6]);

fn row_index(row: RowCategory) -> usize {
    ROW_ORDER.iter().position(|&r| r == row).unwrap_or(0)
}

impl RowCounts {
    pub fn get(&self, row: RowCategory) -> f64 {
        self.0[row_index(row)]
    }

    pub fn add(&mut self, row: RowCategory, count: f64) {
        self.0[row_index(row)] += count;
    }
}

impl Serialize for RowCounts {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(ROW_ORDER.iter().map(|&r| (r.as_str(), self.get(r))))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct RowsByHand {
    pub left: RowCounts,
    pub right: RowCounts,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErgonomicsAggregation {
    pub finger: FingerCounts,
    pub hand: HandCounts,
    pub row: RowCounts,
    pub row_by_hand: RowsByHand,
    pub total: f64,
    /// Counted keys without a finger; still in the total.
    pub unmapped_finger: f64,
}

/// The estimate of every key by `"row,col"`.
pub fn ergonomics_by_pos(keys: &[KleKey]) -> IndexMap<String, ErgonomicsMeta> {
    build_ergonomics_by_pos(keys).into_iter().map(|(pos, meta)| (pos.pos_key(), meta)).collect()
}

/// Folds a heatmap into fingers, hands and rows. An assigned finger
/// overrides the estimate, hand included; the row is the key's place.
pub fn aggregate_ergonomics(
    heatmap: &HeatmapByCell,
    keys: &[KleKey],
    overrides: Option<&FingerAssignments>,
) -> ErgonomicsAggregation {
    let mut out = ErgonomicsAggregation::default();
    let estimates = ergonomics_by_pos(keys);
    for (pos, cell) in heatmap {
        let count = cell.total;
        if count.is_nan() || count <= 0.0 {
            continue;
        }
        let Some(estimate) = estimates.get(pos) else { continue };
        let assigned = overrides.and_then(|o| o.get(pos)).copied();
        let finger = assigned.or(estimate.finger);
        let hand = assigned.map_or(estimate.hand, |f| Some(f.hand()));
        out.total += count;
        match finger {
            Some(finger) => out.finger.add(finger, count),
            None => out.unmapped_finger += count,
        }
        if let Some(hand) = hand {
            out.hand.add(hand, count);
        }
        if let Some(row) = estimate.row {
            out.row.add(row, count);
            match hand {
                Some(HandType::Left) => out.row_by_hand.left.add(row, count),
                Some(HandType::Right) => out.row_by_hand.right.add(row, count),
                None => {}
            }
        }
    }
    out
}

/// A bar of a single-series chart.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CountBar {
    pub label: String,
    pub value: f64,
    pub tooltip: Tooltip,
}

/// The tooltip of a bar of keystroke counts.
pub fn count_tooltip(catalog: &Catalog, locale: Locale, label: &str, value: f64, unit_key: &str) -> Tooltip {
    let value = format!("{} {}", locale::number(locale, value), tr(catalog, unit_key));
    Tooltip { header: None, rows: vec![TooltipRow::new(label, value)], footer: None }
}

fn count_bar(catalog: &Catalog, locale: Locale, label: String, value: f64) -> CountBar {
    let tooltip = count_tooltip(catalog, locale, &label, value, "analyze.unit.keys");
    CountBar { label, value, tooltip }
}

/// A category of a left against right chart; `left` is negative.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PyramidBar {
    pub category: String,
    pub left: f64,
    pub right: f64,
    pub tooltip: Tooltip,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pyramid {
    pub bars: Vec<PyramidBar>,
    /// Symmetric around zero; the tick labels are the absolute values.
    pub axis: Axis,
}

pub const PYRAMID_LEFT_COLOR: Color = Color::Token(Token::AccentHover);
pub const PYRAMID_RIGHT_COLOR: Color = Color::Token(Token::Danger);

fn pyramid(catalog: &Catalog, locale: Locale, rows: Vec<(String, f64, f64)>) -> Pyramid {
    let max = rows.iter().fold(1.0, |max: f64, (_, l, r)| max.max(l.abs().max(*r)));
    let unit = tr(catalog, "analyze.unit.keys");
    let bars = rows
        .into_iter()
        .map(|(category, left, right)| {
            let count = |n: f64| format!("{} {unit}", locale::number(locale, n));
            let tooltip = Tooltip {
                header: Some(category.clone()),
                rows: vec![
                    TooltipRow::new(tr(catalog, "analyze.ergonomics.hand.left"), count(left)),
                    TooltipRow::new(tr(catalog, "analyze.ergonomics.hand.right"), count(right)),
                ],
                footer: None,
            };
            // A zero stays positive, so that it stacks on the right of the
            // axis.
            PyramidBar { category, left: if left == 0.0 { 0.0 } else { -left }, right, tooltip }
        })
        .collect();
    Pyramid { bars, axis: Axis::fixed(-max, max) }
}

/// The tick label of a pyramid's axis.
pub fn pyramid_tick_label(locale: Locale, value: f64) -> String {
    locale::number(locale, value.abs())
}

/// The four charts of the snapshot view.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ErgonomicsCharts {
    pub hand: Vec<CountBar>,
    pub row: Vec<CountBar>,
    pub finger_pyramid: Pyramid,
    pub row_pyramid: Pyramid,
}

/// The finger kinds of the pyramid, thumbs first.
const FINGER_KINDS: [(&str, FingerType, FingerType); 5] = [
    ("thumb", FingerType::LeftThumb, FingerType::RightThumb),
    ("index", FingerType::LeftIndex, FingerType::RightIndex),
    ("middle", FingerType::LeftMiddle, FingerType::RightMiddle),
    ("ring", FingerType::LeftRing, FingerType::RightRing),
    ("pinky", FingerType::LeftPinky, FingerType::RightPinky),
];

pub fn ergonomics_charts(
    catalog: &Catalog,
    locale: Locale,
    aggregation: &ErgonomicsAggregation,
) -> ErgonomicsCharts {
    let row_name =
        |row: RowCategory| tr(catalog, &format!("analyze.ergonomics.rowCategory.{}", row.as_str()));
    let hand = [HandType::Left, HandType::Right]
        .into_iter()
        .map(|h| {
            let label = tr(catalog, &format!("analyze.ergonomics.hand.{}", h.as_str()));
            count_bar(catalog, locale, label, aggregation.hand.get(h))
        })
        .collect();
    let row =
        ROW_ORDER.iter().map(|&r| count_bar(catalog, locale, row_name(r), aggregation.row.get(r))).collect();
    let fingers = FINGER_KINDS
        .iter()
        .map(|&(kind, left, right)| {
            let category = tr(catalog, &format!("analyze.ergonomics.fingerKind.{kind}"));
            (category, aggregation.finger.get(left), aggregation.finger.get(right))
        })
        .collect();
    let rows = ROW_ORDER
        .iter()
        .map(|&r| (row_name(r), aggregation.row_by_hand.left.get(r), aggregation.row_by_hand.right.get(r)))
        .collect();
    ErgonomicsCharts {
        hand,
        row,
        finger_pyramid: pyramid(catalog, locale, fingers),
        row_pyramid: pyramid(catalog, locale, rows),
    }
}

/// A key of the finger assignment dialog.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FingerKey {
    /// The finger's short name, after `*` for an assigned one.
    pub label: String,
    pub color: Hsl,
}

/// The keys that have a finger, by position: the assigned one, else the one
/// their place suggests.
pub fn finger_assignment_keys(
    catalog: &Catalog,
    theme: Theme,
    keys: &[KleKey],
    assignments: &FingerAssignments,
) -> IndexMap<String, FingerKey> {
    let context = build_ergonomics_context(keys);
    let mut out = IndexMap::new();
    for key in keys {
        let (row, col) = key.matrix_pos().map_or((0.0, 0.0), |p| (f64::from(p.row), f64::from(p.col)));
        let pos = pos_key(row, col);
        let assigned = assignments.get(&pos).copied();
        let estimate = || context.as_ref().and_then(|c| estimate_ergonomics_with_context(key, c).finger);
        let Some(finger) = assigned.or_else(estimate) else { continue };
        let short = tr(catalog, &format!("analyze.finger.short.{}", finger.as_str()));
        let mark = if assignments.contains_key(&pos) { "*" } else { "" };
        out.insert(pos, FingerKey { label: format!("{mark}{short}"), color: finger_color(finger, theme) });
    }
    out
}
