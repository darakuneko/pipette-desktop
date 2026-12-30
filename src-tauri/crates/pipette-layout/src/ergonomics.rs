// SPDX-License-Identifier: GPL-2.0-or-later
//! Finger, hand and row estimated from the geometry of the keys.

use std::collections::HashMap;

use indexmap::{IndexMap, IndexSet};

use crate::js;
use crate::types::{KeyPosition, KleKey, MatrixPos};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FingerType {
    LeftPinky,
    LeftRing,
    LeftMiddle,
    LeftIndex,
    LeftThumb,
    RightThumb,
    RightIndex,
    RightMiddle,
    RightRing,
    RightPinky,
}

/// The ten fingers, left to right.
pub const FINGER_LIST: [FingerType; 10] = [
    FingerType::LeftPinky,
    FingerType::LeftRing,
    FingerType::LeftMiddle,
    FingerType::LeftIndex,
    FingerType::LeftThumb,
    FingerType::RightThumb,
    FingerType::RightIndex,
    FingerType::RightMiddle,
    FingerType::RightRing,
    FingerType::RightPinky,
];

impl FingerType {
    /// The name stored in finger assignment overrides.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LeftPinky => "left-pinky",
            Self::LeftRing => "left-ring",
            Self::LeftMiddle => "left-middle",
            Self::LeftIndex => "left-index",
            Self::LeftThumb => "left-thumb",
            Self::RightThumb => "right-thumb",
            Self::RightIndex => "right-index",
            Self::RightMiddle => "right-middle",
            Self::RightRing => "right-ring",
            Self::RightPinky => "right-pinky",
        }
    }

    /// The finger of a stored name; `None` for any other text.
    pub fn from_name(name: &str) -> Option<Self> {
        FINGER_LIST.into_iter().find(|finger| finger.as_str() == name)
    }

    pub fn hand(self) -> HandType {
        match self {
            Self::LeftPinky | Self::LeftRing | Self::LeftMiddle | Self::LeftIndex | Self::LeftThumb => {
                HandType::Left
            }
            _ => HandType::Right,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandType {
    Left,
    Right,
}

impl HandType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowCategory {
    Number,
    Top,
    Home,
    Bottom,
    Thumb,
    Function,
}

impl RowCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Top => "top",
            Self::Home => "home",
            Self::Bottom => "bottom",
            Self::Thumb => "thumb",
            Self::Function => "function",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ErgonomicsMeta {
    pub finger: Option<FingerType>,
    pub hand: Option<HandType>,
    pub row: Option<RowCategory>,
}

/// Whether `value` has the "row,col" shape of a position key: two runs of
/// ASCII digits separated by a comma.
pub fn is_pos_key(value: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    value.split_once(',').is_some_and(|(row, col)| digits(row) && digits(col))
}

const ROW_CLUSTER_Y_THRESHOLD: f64 = 0.5;
const SPLIT_GAP_MIN_UNITS: f64 = 1.5;
const SPLIT_GAP_RATIO: f64 = 1.5;

fn center_x(key: &KleKey) -> f64 {
    key.x + key.width / 2.0
}

fn center_y(key: &KleKey) -> f64 {
    key.y + key.height / 2.0
}

/// The switch a key counts as in the estimates. An encoder key counts as
/// switch (0, 0), so it takes part in that switch's row and hand, and its
/// estimate replaces the one of (0, 0) when it comes later.
fn estimate_pos(key: &KleKey) -> Option<MatrixPos> {
    match key.position {
        KeyPosition::Switch(pos) => pos,
        KeyPosition::Encoder(_) => Some(MatrixPos::new(0, 0)),
    }
}

fn contains(keys: &[KleKey], pos: MatrixPos) -> bool {
    keys.iter().any(|key| estimate_pos(key) == Some(pos))
}

/// Rows of keys by center Y, top to bottom, each sorted left to right.
pub fn cluster_rows_by_y(keys: &[KleKey]) -> Vec<Vec<KleKey>> {
    let mut sorted: Vec<&KleKey> = keys.iter().collect();
    sorted.sort_by(|a, b| js::compare(center_y(a), center_y(b)));

    let mut clusters: Vec<Vec<KleKey>> = Vec::new();
    for key in sorted {
        match clusters.last_mut() {
            Some(cluster)
                if cluster
                    .last()
                    .is_some_and(|previous| center_y(key) - center_y(previous) < ROW_CLUSTER_Y_THRESHOLD) =>
            {
                cluster.push(key.clone());
            }
            _ => clusters.push(vec![key.clone()]),
        }
    }
    for cluster in &mut clusters {
        cluster.sort_by(|a, b| js::compare(center_x(a), center_x(b)));
    }
    clusters
}

/// The center gap of a split keyboard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitGap {
    pub gap: f64,
    pub mid_x: f64,
}

/// The widest horizontal gap between key centers, when it is at least 1.5
/// units and clearly wider than the next one.
pub fn detect_split_gap(keys: &[KleKey]) -> Option<SplitGap> {
    if keys.len() < 2 {
        return None;
    }
    let mut xs: Vec<f64> = keys.iter().map(center_x).collect();
    xs.sort_by(|&a, &b| js::compare(a, b));
    let mut widest = SplitGap { gap: 0.0, mid_x: 0.0 };
    let mut gaps = Vec::new();
    for pair in xs.windows(2) {
        let gap = pair[1] - pair[0];
        gaps.push(gap);
        if gap > widest.gap {
            widest = SplitGap { gap, mid_x: (pair[1] + pair[0]) / 2.0 };
        }
    }
    if gaps.len() < 2 {
        return None;
    }
    gaps.sort_by(|&a, &b| js::compare(b, a));
    let second = gaps[1];
    (widest.gap >= SPLIT_GAP_MIN_UNITS && widest.gap > second * SPLIT_GAP_RATIO).then_some(widest)
}

/// The positions of the bottom row, taken as the thumb row. Empty with fewer
/// than two rows.
pub fn detect_thumb_set(row_clusters: &[Vec<KleKey>]) -> IndexSet<MatrixPos> {
    if row_clusters.len() < 2 {
        return IndexSet::new();
    }
    row_clusters.last().into_iter().flatten().filter_map(estimate_pos).collect()
}

/// The hand of an x position; the boundary itself is left.
pub fn estimate_hand_from_x(x: f64, hand_mid_x: f64) -> HandType {
    if x <= hand_mid_x { HandType::Left } else { HandType::Right }
}

/// The x that splits the hands: between the two middle keys of the home row
/// (third from the bottom), or the middle of the bounds without one.
fn compute_hand_mid_x(row_clusters: &[Vec<KleKey>], min_x: f64, max_x: f64) -> f64 {
    let home = row_clusters.len().checked_sub(3).map(|i| &row_clusters[i]);
    match home {
        Some(row) if row.len() >= 2 => {
            let mut xs: Vec<f64> = row.iter().map(center_x).collect();
            xs.sort_by(|&a, &b| js::compare(a, b));
            let mid = xs.len() / 2;
            (xs[mid - 1] + xs[mid]) / 2.0
        }
        _ => (min_x + max_x) / 2.0,
    }
}

fn row_category_for_index(index: usize, total: usize) -> Option<RowCategory> {
    let bottom = total - 1;
    if index == bottom {
        return Some(RowCategory::Thumb);
    }
    const ORDER: [RowCategory; 5] = [
        RowCategory::Bottom,
        RowCategory::Home,
        RowCategory::Top,
        RowCategory::Number,
        RowCategory::Function,
    ];
    ORDER.get(bottom - index - 1).copied()
}

/// The row category of a switch; `None` with a single row or for a switch in
/// no cluster.
pub fn estimate_row_category_from_clusters(
    pos: MatrixPos,
    row_clusters: &[Vec<KleKey>],
) -> Option<RowCategory> {
    if row_clusters.len() < 2 {
        return None;
    }
    let index = row_clusters.iter().position(|cluster| contains(cluster, pos))?;
    row_category_for_index(index, row_clusters.len())
}

/// The places of one hand's keys in a row, without the thumb keys.
#[derive(Default)]
struct HandRow {
    len: usize,
    /// Each switch's first place, left to right.
    places: HashMap<MatrixPos, usize>,
}

/// What looking a switch up in the row clusters gives, worked out once.
struct FingerTable {
    /// The first cluster each switch is in.
    cluster_of: HashMap<MatrixPos, usize>,
    /// Per cluster, the left and the right hand.
    hands: Vec<[HandRow; 2]>,
}

impl FingerTable {
    fn new(row_clusters: &[Vec<KleKey>], thumb_set: &IndexSet<MatrixPos>, hand_mid_x: f64) -> Self {
        let mut cluster_of = HashMap::new();
        let mut hands = Vec::with_capacity(row_clusters.len());
        for (i, cluster) in row_clusters.iter().enumerate() {
            let mut row: [HandRow; 2] = Default::default();
            for key in cluster {
                let pos = estimate_pos(key);
                if let Some(pos) = pos {
                    cluster_of.entry(pos).or_insert(i);
                }
                if pos.is_some_and(|pos| thumb_set.contains(&pos)) {
                    continue;
                }
                // A NaN center is on neither side.
                let cx = center_x(key);
                let hand = if cx <= hand_mid_x {
                    &mut row[0]
                } else if cx > hand_mid_x {
                    &mut row[1]
                } else {
                    continue;
                };
                if let Some(pos) = pos {
                    hand.places.entry(pos).or_insert(hand.len);
                }
                hand.len += 1;
            }
            hands.push(row);
        }
        Self { cluster_of, hands }
    }

    fn finger(&self, pos: MatrixPos, thumb_set: &IndexSet<MatrixPos>, hand: HandType) -> Option<FingerType> {
        use FingerType::*;
        if thumb_set.contains(&pos) {
            return Some(if hand == HandType::Left { LeftThumb } else { RightThumb });
        }
        let row = self.hands.get(*self.cluster_of.get(&pos)?)?;
        let (row, fingers) = match hand {
            HandType::Left => (&row[0], [LeftIndex, LeftMiddle, LeftRing, LeftPinky]),
            HandType::Right => (&row[1], [RightIndex, RightMiddle, RightRing, RightPinky]),
        };
        let place = *row.places.get(&pos)?;
        let distance = match hand {
            HandType::Left => row.len - 1 - place,
            HandType::Right => place,
        };
        // 0 and 1 are both the index finger.
        Some(fingers[distance.saturating_sub(1).min(3)])
    }

    fn row(&self, pos: MatrixPos) -> Option<RowCategory> {
        if self.hands.len() < 2 {
            return None;
        }
        row_category_for_index(*self.cluster_of.get(&pos)?, self.hands.len())
    }
}

/// The finger of a key from its place in its row on the same hand: the four
/// columns nearest the middle are index to pinky. Thumb row keys are thumbs.
pub fn estimate_finger_from_xy(
    key: &KleKey,
    row_clusters: &[Vec<KleKey>],
    thumb_set: &IndexSet<MatrixPos>,
    hand: HandType,
    hand_mid_x: f64,
) -> Option<FingerType> {
    FingerTable::new(row_clusters, thumb_set, hand_mid_x).finger(estimate_pos(key)?, thumb_set, hand)
}

/// The geometry the estimate needs, built once per layout.
#[derive(Debug, Clone, PartialEq)]
pub struct ErgonomicsContext {
    pub row_clusters: Vec<Vec<KleKey>>,
    pub thumb_set: IndexSet<MatrixPos>,
    pub split_mid_x: Option<f64>,
    pub hand_mid_x: f64,
}

/// `None` without keys.
pub fn build_ergonomics_context(keys: &[KleKey]) -> Option<ErgonomicsContext> {
    if keys.is_empty() {
        return None;
    }
    let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
    for x in keys.iter().map(center_x) {
        if x < min_x {
            min_x = x;
        }
        if x > max_x {
            max_x = x;
        }
    }
    let split_mid_x = detect_split_gap(keys).map(|gap| gap.mid_x);
    let row_clusters = cluster_rows_by_y(keys);
    let thumb_set = detect_thumb_set(&row_clusters);
    let hand_mid_x = split_mid_x.unwrap_or_else(|| compute_hand_mid_x(&row_clusters, min_x, max_x));
    Some(ErgonomicsContext { row_clusters, thumb_set, split_mid_x, hand_mid_x })
}

pub fn estimate_ergonomics_with_context(key: &KleKey, ctx: &ErgonomicsContext) -> ErgonomicsMeta {
    let hand = estimate_hand_from_x(center_x(key), ctx.hand_mid_x);
    ErgonomicsMeta {
        finger: estimate_finger_from_xy(key, &ctx.row_clusters, &ctx.thumb_set, hand, ctx.hand_mid_x),
        hand: Some(hand),
        row: estimate_pos(key).and_then(|pos| estimate_row_category_from_clusters(pos, &ctx.row_clusters)),
    }
}

/// The estimate for one key among `all_keys`; empty without keys.
pub fn estimate_ergonomics(key: &KleKey, all_keys: &[KleKey]) -> ErgonomicsMeta {
    build_ergonomics_context(all_keys)
        .map(|ctx| estimate_ergonomics_with_context(key, &ctx))
        .unwrap_or_default()
}

/// The estimate of every switch. Finger overrides are looked up with
/// [`MatrixPos::pos_key`].
pub fn build_ergonomics_by_pos(keys: &[KleKey]) -> IndexMap<MatrixPos, ErgonomicsMeta> {
    let Some(ctx) = build_ergonomics_context(keys) else {
        return IndexMap::new();
    };
    let table = FingerTable::new(&ctx.row_clusters, &ctx.thumb_set, ctx.hand_mid_x);
    keys.iter()
        .filter_map(|key| {
            let pos = estimate_pos(key)?;
            let hand = estimate_hand_from_x(center_x(key), ctx.hand_mid_x);
            let meta = ErgonomicsMeta {
                finger: table.finger(pos, &ctx.thumb_set, hand),
                hand: Some(hand),
                row: table.row(pos),
            };
            Some((pos, meta))
        })
        .collect()
}
