// SPDX-License-Identifier: GPL-2.0-or-later
//! The tables of the Bigrams tab: the count and interval rankings and the
//! classes table.

use pipette_i18n::Catalog;
use pipette_keycodes::KeycodeTable;
use pipette_stats::format::{fmt_ms, format_percent_label};
use pipette_stats::js;
use pipette_stats::locale::{self, Locale};
use serde::Serialize;

use super::*;
use crate::EMPTY_STAT_VALUE;
use crate::text::{tr, tr_with};

/// The row counts the list size selects offer.
pub const LIST_LIMIT_OPTIONS: [u32; 10] = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100];

/// The options with `value` added when it is not one of them.
pub fn list_limit_options(value: u32) -> Vec<u32> {
    let mut options = LIST_LIMIT_OPTIONS.to_vec();
    if !options.contains(&value) {
        options.push(value);
        options.sort_unstable();
    }
    options
}

/// The threshold an input's text commits: a whole number of 0 or more, 0 for
/// blank or unreadable text.
pub fn parse_pair_interval_threshold(text: &str) -> f64 {
    let text = text.trim();
    text.parse::<f64>().ok().filter(|n| n.is_finite()).map_or(0.0, |n| n.floor().max(0.0))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SortKey {
    Count,
    AvgIki,
    Sd,
    P95,
    Rollover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SortDirection {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SortState {
    pub key: SortKey,
    #[serde(rename = "dir")]
    pub direction: SortDirection,
}

impl SortState {
    /// The count ranking's first order.
    pub const TOP: Self = Self { key: SortKey::Count, direction: SortDirection::Desc };
    /// The interval ranking's first order.
    pub const SLOW: Self = Self { key: SortKey::AvgIki, direction: SortDirection::Desc };

    /// A click on a column: flips the direction of the active one, else sorts
    /// by it, largest first.
    pub fn toggled(self, key: SortKey) -> Self {
        let direction = match (self.key == key, self.direction) {
            (true, SortDirection::Desc) => SortDirection::Asc,
            _ => SortDirection::Desc,
        };
        Self { key, direction }
    }

    /// The arrow beside a column's name.
    pub fn indicator(self, key: SortKey) -> &'static str {
        match (self.key == key, self.direction) {
            (false, _) => "",
            (true, SortDirection::Asc) => " ▲",
            (true, SortDirection::Desc) => " ▼",
        }
    }
}

/// Missing values go last in both directions.
pub fn compare_numeric(a: Option<f64>, b: Option<f64>, direction: SortDirection) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => match direction {
            SortDirection::Asc => js::compare(a, b),
            SortDirection::Desc => js::compare(b, a),
        },
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingRow {
    pub ngram_id: String,
    pub label: String,
    pub count: f64,
    pub avg_iki: Option<f64>,
    pub sd: Option<f64>,
    /// Only the interval ranking has it.
    pub p95: Option<f64>,
    pub rollover: Option<f64>,
    /// The cells' text: count, average, deviation, p95 and rollover.
    pub cells: RankingCells,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingCells {
    pub count: String,
    pub avg_iki: String,
    pub sd: String,
    pub p95: String,
    pub rollover: String,
}

impl RankingRow {
    fn value(&self, key: SortKey) -> Option<f64> {
        match key {
            SortKey::Count => Some(self.count),
            SortKey::AvgIki => self.avg_iki,
            SortKey::Sd => self.sd,
            SortKey::P95 => self.p95,
            SortKey::Rollover => self.rollover,
        }
    }
}

/// What the rankings name their pairs with.
pub struct RankingNames<'a> {
    pub table: &'a KeycodeTable,
    pub qmk_by_code: Option<&'a QmkByCode>,
    pub vial_protocol: Option<i32>,
}

fn fill_rows(locale: Locale, names: &RankingNames<'_>, rows: &mut [RankingRow]) {
    let labels = bigram_pair_labels(
        names.table,
        rows.iter().map(|r| r.ngram_id.as_str()),
        names.qmk_by_code,
        names.vial_protocol,
    );
    for (row, label) in rows.iter_mut().zip(labels) {
        row.label = label;
        row.cells = RankingCells {
            count: locale::number(locale, row.count),
            avg_iki: fmt_ms(row.avg_iki),
            sd: fmt_ms(row.sd),
            p95: fmt_ms(row.p95),
            rollover: format_percent_label(row.rollover),
        };
    }
}

fn row(entry: &BigramEntry, avg_iki: Option<f64>, p95: Option<f64>) -> RankingRow {
    RankingRow {
        ngram_id: entry.ngram_id.clone(),
        label: String::new(),
        count: entry.count,
        avg_iki,
        sd: entry.sd,
        p95,
        rollover: entry.rollover_ratio(),
        cells: RankingCells::default(),
    }
}

/// The first `limit` entries (the query ranks them by count), sorted.
pub fn top_ranking(
    locale: Locale,
    names: &RankingNames<'_>,
    entries: &[BigramEntry],
    limit: f64,
    sort: SortState,
) -> Vec<RankingRow> {
    let mut rows: Vec<RankingRow> =
        entries.iter().take(limit.max(0.0) as usize).map(|e| row(e, e.avg_iki, None)).collect();
    fill_rows(locale, names, &mut rows);
    rows.sort_by(|a, b| compare_numeric(a.value(sort.key), b.value(sort.key), sort.direction));
    rows
}

/// The pairs at or above the threshold, sorted, then cut to `limit`.
pub fn slow_ranking(
    locale: Locale,
    names: &RankingNames<'_>,
    entries: &[BigramEntry],
    limit: f64,
    min_avg_iki_ms: f64,
    sort: SortState,
) -> Vec<RankingRow> {
    let mut rows: Vec<RankingRow> = entries
        .iter()
        .filter_map(|e| {
            let average = avg_iki_at_or_above_threshold(&e.hist, min_avg_iki_ms)?;
            Some(row(e, Some(average), e.p95()))
        })
        .collect();
    rows.sort_by(|a, b| compare_numeric(a.value(sort.key), b.value(sort.key), sort.direction));
    rows.truncate(limit.max(0.0) as usize);
    fill_rows(locale, names, &mut rows);
    rows
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClassRow {
    pub name: String,
    pub avg: String,
    pub count: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassesTable {
    /// `None` without a snapshot, which hand usage needs.
    pub hand_usage: Option<Vec<ClassRow>>,
    /// Shown in place of the hand usage rows without a snapshot.
    pub hand_usage_note: Option<String>,
    pub word_position: Vec<ClassRow>,
    /// Left and right minus alternation, and initiation minus in word.
    /// `label: +N ms` for left and right against alternation and initiation
    /// against in-word; explained by `analyze.bigrams.classes.deltaTooltip`.
    pub delta_left: String,
    pub delta_right: String,
    pub delta_initiation: String,
    /// `N% of pairs classified`, with a snapshot and pairs.
    pub coverage: Option<String>,
    pub excluded_note: Option<String>,
}

/// `+12 ms` or `-12 ms`, a dash when a side is missing.
pub fn format_delta(value: Option<f64>) -> String {
    let Some(value) = value else { return EMPTY_STAT_VALUE.to_owned() };
    let rounded = js::round(value);
    format!("{}{} ms", if rounded > 0.0 { "+" } else { "" }, js::number(rounded))
}

pub fn classes_table(
    catalog: &Catalog,
    locale: Locale,
    classes: &ClassAggregate,
    words: &WordPositionAggregate,
    has_snapshot: bool,
) -> ClassesTable {
    let name = |key: &str| tr(catalog, &format!("analyze.bigrams.classes.className.{key}"));
    let row = |key: &str, total: &HistTotal| ClassRow {
        name: name(key),
        avg: fmt_ms(class_avg_or_none(total)),
        count: locale::number(locale, total.count),
    };
    let difference = |a: &HistTotal, b: &HistTotal| Some(class_avg_or_none(a)? - class_avg_or_none(b)?);
    let totals = &classes.totals;
    let delta = |key: &str, value: Option<f64>| {
        format!("{}: {}", tr(catalog, &format!("analyze.bigrams.classes.{key}")), format_delta(value))
    };
    let hand_usage = has_snapshot.then(|| {
        BigramClass::CLASSIFIED
            .iter()
            .filter_map(|&class| Some(row(class.as_str(), totals.get(class)?)))
            .collect()
    });
    let coverage = (has_snapshot && classes.total_count != 0.0).then(|| {
        let percent =
            js::round(((classes.total_count - classes.unknown_count) / classes.total_count) * 100.0);
        tr_with(catalog, "analyze.bigrams.classes.coverage", [("percent", percent.into())])
    });
    let excluded_note = (words.excluded_count > 0.0).then(|| {
        tr_with(catalog, "analyze.bigrams.classes.excludedNote", [("count", words.excluded_count.into())])
    });
    let hand_usage_note = (!has_snapshot).then(|| tr(catalog, "analyze.bigrams.classes.noSnapshot"));
    ClassesTable {
        hand_usage,
        hand_usage_note,
        word_position: vec![row("initiation", &words.initiation), row("inWord", &words.in_word)],
        delta_left: delta("deltaLeft", difference(&totals.left, &totals.alternation)),
        delta_right: delta("deltaRight", difference(&totals.right, &totals.alternation)),
        delta_initiation: delta("deltaInitiation", difference(&words.initiation, &words.in_word)),
        coverage,
        excluded_note,
    }
}

/// What the finger interval chart says in place of its bars.
pub fn finger_bars_note(catalog: &Catalog, has_snapshot: bool, bars: usize) -> Option<String> {
    if !has_snapshot {
        Some(tr(catalog, "analyze.bigrams.fingerIki.noSnapshot"))
    } else {
        (bars == 0).then(|| tr(catalog, "analyze.bigrams.empty"))
    }
}
