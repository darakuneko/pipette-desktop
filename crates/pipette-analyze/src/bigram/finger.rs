// SPDX-License-Identifier: GPL-2.0-or-later
//! The finger of every keycode and the finger pairs of the bigrams.

use std::collections::HashMap;

use indexmap::IndexMap;
use pipette_i18n::Catalog;
use pipette_keycodes::KeycodeTable;
use pipette_layout::ergonomics::FingerType;
use pipette_stats::js;
use pipette_stats::locale::{self, Locale};
use serde::{Serialize, Serializer};

use super::{BigramEntry, HistTotal, avg_iki_at_or_above_threshold, parse_bigram_id};
use crate::chart::{Tooltip, TooltipRow};
use crate::color::{Color, Token};
use crate::ergonomics::ergonomics_by_pos;
use crate::filters::FingerAssignments;
use crate::snapshot::{KeymapSnapshot, SnapshotLayout};
use crate::text::tr;

/// The finger that types each keycode.
pub type KeycodeFingers = HashMap<i64, FingerType>;

/// The fingers of layer 0's keycodes, from the keys' places and the assigned
/// fingers; the first key of a keycode wins. Keycodes are numbered under
/// `vial_protocol`, as the bigrams recorded them.
pub fn build_keycode_finger_map(
    table: &KeycodeTable,
    snapshot: &KeymapSnapshot,
    layout: &SnapshotLayout,
    overrides: Option<&FingerAssignments>,
    vial_protocol: Option<i32>,
) -> KeycodeFingers {
    let table = table.with_protocol(vial_protocol);
    let mut out = KeycodeFingers::new();
    if snapshot.keymap.is_empty() {
        return out;
    }
    let estimates = ergonomics_by_pos(&layout.keys);
    for &(row, col) in &layout.cells {
        let Some(qmk_id) = snapshot.qmk_id(0.0, row, col) else { continue };
        let code = table.deserialize(qmk_id);
        if out.contains_key(&code) {
            continue;
        }
        let pos = pipette_layout::pos_key(row, col);
        let finger = overrides
            .and_then(|o| o.get(&pos))
            .copied()
            .or_else(|| estimates.get(&pos).and_then(|m| m.finger));
        if let Some(finger) = finger {
            out.insert(code, finger);
        }
    }
    out
}

/// The finger map of a snapshot under its own protocol; empty without a
/// snapshot or its keys.
pub fn snapshot_finger_map(
    table: &KeycodeTable,
    snapshot: Option<&KeymapSnapshot>,
    overrides: Option<&FingerAssignments>,
) -> KeycodeFingers {
    match snapshot.and_then(|s| Some((s, s.layout.as_ref()?))) {
        Some((snapshot, layout)) if !layout.keys.is_empty() => {
            build_keycode_finger_map(table, snapshot, layout, overrides, snapshot.vial_protocol)
        }
        _ => KeycodeFingers::new(),
    }
}

/// The fingers of a pair's two keys and whether they are the same key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairFingers {
    pub prev: Option<FingerType>,
    pub curr: Option<FingerType>,
    pub same_keycode: bool,
}

pub fn resolve_pair_fingers_from_codes(prev: i64, curr: i64, fingers: &KeycodeFingers) -> PairFingers {
    PairFingers {
        prev: fingers.get(&prev).copied(),
        curr: fingers.get(&curr).copied(),
        same_keycode: prev == curr,
    }
}

pub fn resolve_pair_fingers(ngram_id: &str, fingers: &KeycodeFingers) -> PairFingers {
    parse_bigram_id(ngram_id)
        .map_or(PairFingers { prev: None, curr: None, same_keycode: false }, |(prev, curr)| {
            resolve_pair_fingers_from_codes(prev, curr, fingers)
        })
}

/// Totals by the previous and current finger, in the order they appear.
pub type FingerPairs = IndexMap<FingerPair, HistTotal>;

/// A previous and a current finger, written `left-index_right-pinky`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FingerPair(pub FingerType, pub FingerType);

impl FingerPair {
    pub fn id(self) -> String {
        format!("{}_{}", self.0.as_str(), self.1.as_str())
    }
}

impl Serialize for FingerPair {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.id())
    }
}

/// Pairs with a key of no finger are left out.
pub fn aggregate_finger_pairs(entries: &[BigramEntry], fingers: &KeycodeFingers) -> FingerPairs {
    let mut out = FingerPairs::new();
    for entry in entries {
        let pair = resolve_pair_fingers(&entry.ngram_id, fingers);
        let (Some(prev), Some(curr)) = (pair.prev, pair.curr) else { continue };
        out.entry(FingerPair(prev, curr)).or_default().add(entry.count, &entry.hist);
    }
    out
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FingerSort {
    /// Slowest first.
    #[default]
    Desc,
    Asc,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FingerBar {
    pub id: String,
    pub label: String,
    /// The average interval in ms.
    pub value: f64,
    pub count: f64,
    pub color: Color,
    /// The label at the bar's end.
    pub end_label: String,
    pub tooltip: Tooltip,
}

/// The finger pairs at or above the threshold, sorted by average interval.
pub fn finger_bars(
    catalog: &Catalog,
    locale: Locale,
    entries: &[BigramEntry],
    fingers: &KeycodeFingers,
    limit: f64,
    sort: FingerSort,
    min_avg_iki_ms: f64,
) -> Vec<FingerBar> {
    if fingers.is_empty() {
        return Vec::new();
    }
    let short = |f: FingerType| tr(catalog, &format!("analyze.finger.short.{}", f.as_str()));
    let mut bars: Vec<FingerBar> = aggregate_finger_pairs(entries, fingers)
        .into_iter()
        .filter_map(|(pair, total)| {
            let value = avg_iki_at_or_above_threshold(&total.hist, min_avg_iki_ms)?;
            let label = format!("{} → {}", short(pair.0), short(pair.1));
            let ms = format!("{} ms", js::number(js::round(value)));
            let tooltip = Tooltip {
                header: Some(label.clone()),
                rows: vec![
                    TooltipRow::new(
                        tr(catalog, "analyze.bigrams.cellTooltipOccurrencesLabel"),
                        locale::number(locale, total.count),
                    ),
                    TooltipRow::new(tr(catalog, "analyze.bigrams.cellTooltipAvgIkiLabel"), ms.clone()),
                ],
                footer: None,
            };
            let left = pair.0.hand() == pipette_layout::ergonomics::HandType::Left;
            Some(FingerBar {
                id: pair.id(),
                label,
                value,
                count: total.count,
                color: Color::Token(if left { Token::AccentHover } else { Token::Danger }),
                end_label: ms,
                tooltip,
            })
        })
        .collect();
    let direction = if sort == FingerSort::Desc { 1.0 } else { -1.0 };
    // Finger names are lower-case letters and hyphens, which compare as
    // `localeCompare` does.
    bars.sort_by(|a, b| js::compare(direction * (b.value - a.value), 0.0).then_with(|| a.id.cmp(&b.id)));
    bars.truncate(limit.max(0.0) as usize);
    bars
}
