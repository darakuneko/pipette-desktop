// SPDX-License-Identifier: GPL-2.0-or-later
//! What the Bigrams tab shows: the count ranking, the interval ranking, the
//! finger pairs and the classes of the pairs. Triples have the two rankings
//! only.

use std::sync::Arc;

use gpui_kit::SharedString;
use pipette_analyze::bigram::{
    ClassesTable, FingerSort, RankingNames, RankingRow, SortState, aggregate_bigram_classes,
    aggregate_word_position, classes_table, finger_bars, finger_bars_note, slow_ranking, snapshot_finger_map,
    top_ranking,
};
use pipette_analyze::chart::Axis;
use pipette_analyze::filters::{BigramFilters, pane_prefs};
use pipette_analyze::snapshot::build_snapshot_qmk_by_code;

use super::chart::{HBar, HBarData};
use super::model::{Format, Input};

/// The room of the finger pair names.
const NAMES: f32 = 100.;
const ROW: f32 = 24.;
const PADDING: f32 = 16.;

/// The orders picked in the tables and the chart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BigramSorts {
    pub top: SortState,
    pub slow: SortState,
    pub finger: FingerSort,
}

impl Default for BigramSorts {
    fn default() -> Self {
        Self { top: SortState::TOP, slow: SortState::SLOW, finger: FingerSort::default() }
    }
}

pub enum Fingers {
    /// Said in place of the bars.
    Note(SharedString),
    Bars {
        data: Arc<HBarData>,
        height: f32,
    },
}

/// What only pairs have, not triples.
pub struct Pairs {
    pub fingers: Fingers,
    pub classes: ClassesTable,
}

pub struct Tables {
    pub top: Vec<RankingRow>,
    pub slow: Vec<RankingRow>,
    pub pairs: Option<Pairs>,
    /// More distinct pairs than were read.
    pub capped: bool,
}

pub enum Body {
    /// The pairs are being read; the toggle stays.
    Loading,
    /// No pair in the period.
    Empty,
    Tables(Box<Tables>),
}

pub struct BigramsModel {
    pub filters: BigramFilters,
    pub sorts: BigramSorts,
    pub body: Body,
}

pub fn build(input: &Input, format: &Format) -> BigramsModel {
    let Format { catalog, locale, table, .. } = format;
    let locale = *locale;
    let filters = input.bigrams.clone();
    let sorts = input.sorts;
    let entries = input.rows.bigrams();
    let without = match input.rows.bigrams {
        None => Some(Body::Loading),
        Some(_) => entries.is_empty().then_some(Body::Empty),
    };
    if let Some(body) = without {
        return BigramsModel { filters, sorts, body };
    }
    let snapshot = input.keymap();
    let qmk_by_code = snapshot.map(|s| build_snapshot_qmk_by_code(table, s));
    let vial_protocol = snapshot.and_then(|s| s.vial_protocol);
    let names = RankingNames { table, qmk_by_code: qmk_by_code.as_ref(), vial_protocol };
    let threshold = filters.pair_interval_threshold_ms;
    let top = top_ranking(locale, &names, entries, filters.top_limit, sorts.top);
    let slow = slow_ranking(locale, &names, entries, filters.slow_limit, threshold, sorts.slow);
    let pairs = (filters.gram == 2).then(|| {
        let assigned = pane_prefs(input.analyze()).finger_assignments;
        let fingers = snapshot_finger_map(table, snapshot, Some(&assigned));
        let bars =
            finger_bars(catalog, locale, entries, &fingers, filters.finger_limit, sorts.finger, threshold);
        let chart = match finger_bars_note(catalog, snapshot.is_some(), bars.len()) {
            Some(note) => Fingers::Note(note.into()),
            None => {
                let axis = Axis::from_zero(bars.iter().map(|b| b.value), true)
                    .unwrap_or_else(|| Axis::fixed(0., 1.));
                let ticks = axis
                    .ticks
                    .iter()
                    .map(|&v| pipette_stats::js::number(pipette_stats::js::round(v)).into())
                    .collect();
                let height = (bars.len() as f32 * ROW + PADDING * 2. + 24.).max(120.);
                let data = HBarData {
                    names: bars.iter().map(|b| SharedString::from(b.label.clone())).collect(),
                    bars: bars.iter().map(|b| vec![HBar { from: 0., to: b.value, color: b.color }]).collect(),
                    axis,
                    ticks,
                    ends: bars.iter().map(|b| SharedString::from(b.end_label.clone())).collect(),
                    tooltips: bars.into_iter().map(|b| b.tooltip).collect(),
                    names_width: NAMES,
                    font: 11.,
                    row_lines: false,
                };
                Fingers::Bars { data: Arc::new(data), height }
            }
        };
        let classes = aggregate_bigram_classes(entries, &fingers, None);
        let words = aggregate_word_position(table, entries, vial_protocol);
        let classes = classes_table(catalog, locale, &classes, &words, snapshot.is_some());
        Pairs { fingers: chart, classes }
    });
    let tables = Tables { top, slow, pairs, capped: input.rows.bigrams_truncated() };
    BigramsModel { filters, sorts, body: Body::Tables(Box::new(tables)) }
}
