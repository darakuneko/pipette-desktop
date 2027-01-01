// SPDX-License-Identifier: GPL-2.0-or-later
//! The Activity tab's day-of-week by hour grid, in keystrokes or WPM. A cell
//! under the minimum active time is drawn faded and is not a peak or lowest
//! cell.

use pipette_i18n::Catalog;
use pipette_stats::format::{format_active_duration, format_hour_label, format_share_percent};
use pipette_stats::locale::{self, Locale};
use pipette_stats::wpm::{compute_wpm, format_wpm, is_wpm_qualified};
use pipette_stats::{LocalZone, RangeMs, js};
use pipette_typing_analytics_db::MinuteStatsRow;
use serde::Serialize;

use crate::color::{Color, Token};
use crate::filters::ActivityMetric;
use crate::text::{tr, tr_with};
use crate::{EMPTY_STAT_VALUE, SummaryItem};

/// 0 is Sunday.
pub const ACTIVITY_DOW_COUNT: usize = 7;
pub const ACTIVITY_HOUR_COUNT: usize = 24;
pub const ACTIVITY_CELL_COUNT: usize = ACTIVITY_DOW_COUNT * ACTIVITY_HOUR_COUNT;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityCell {
    pub dow: u32,
    pub hour: u32,
    pub keystrokes: f64,
    pub active_ms: f64,
    pub wpm: f64,
    /// Meets the minimum active time.
    pub qualified: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DowTotal {
    pub dow: u32,
    pub keystrokes: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HourTotal {
    pub hour: u32,
    pub keystrokes: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeystrokesSummary {
    pub total_keystrokes: f64,
    pub active_ms: f64,
    pub peak_cell: Option<ActivityCell>,
    pub most_frequent_dow: Option<DowTotal>,
    /// The hour across all days.
    pub most_frequent_hour: Option<HourTotal>,
    pub active_cells: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WpmCellSummary {
    pub total_keystrokes: f64,
    pub active_ms: f64,
    pub overall_wpm: f64,
    pub peak_cell: Option<ActivityCell>,
    pub lowest_cell: Option<ActivityCell>,
    pub active_cells: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityGrid {
    /// By day of week, then hour.
    pub cells: Vec<ActivityCell>,
    pub max_keystrokes: f64,
    pub max_wpm: f64,
    pub keystrokes_summary: KeystrokesSummary,
    pub wpm_summary: WpmCellSummary,
}

/// The first of the highest positive totals.
fn max_index(totals: &[f64]) -> Option<(u32, f64)> {
    totals
        .iter()
        .enumerate()
        .fold(None, |best, (i, &v)| if v > best.map_or(0.0, |(_, b)| b) { Some((i as u32, v)) } else { best })
}

pub fn build_activity_grid(
    zone: &LocalZone,
    rows: &[MinuteStatsRow],
    range: RangeMs,
    min_active_ms: f64,
) -> ActivityGrid {
    let mut keystrokes = [0.0; ACTIVITY_CELL_COUNT];
    let mut active = [0.0; ACTIVITY_CELL_COUNT];
    let mut total_keystrokes = 0.0;
    let mut total_active = 0.0;
    for row in rows {
        if !range.contains(row.minute_ms) || row.keystrokes <= 0.0 {
            continue;
        }
        let Some(parts) = zone.parts(row.minute_ms) else { continue };
        let index = parts.weekday as usize * ACTIVITY_HOUR_COUNT + parts.hour as usize;
        if index >= ACTIVITY_CELL_COUNT {
            continue;
        }
        keystrokes[index] += row.keystrokes;
        active[index] += js::max(0.0, row.active_ms);
        total_keystrokes += row.keystrokes;
        total_active += js::max(0.0, row.active_ms);
    }

    let mut cells = Vec::with_capacity(ACTIVITY_CELL_COUNT);
    let mut max_keystrokes = 0.0;
    let mut max_wpm = 0.0;
    let mut peak_keys: Option<usize> = None;
    let mut peak_wpm: Option<usize> = None;
    let mut lowest_wpm: Option<usize> = None;
    let mut active_cells = 0;
    let mut dow_totals = [0.0; ACTIVITY_DOW_COUNT];
    let mut hour_totals = [0.0; ACTIVITY_HOUR_COUNT];
    for index in 0..ACTIVITY_CELL_COUNT {
        let (dow, hour) = (index / ACTIVITY_HOUR_COUNT, index % ACTIVITY_HOUR_COUNT);
        let (keys, ms) = (keystrokes[index], active[index]);
        let wpm = compute_wpm(keys, ms);
        let qualified = is_wpm_qualified(keys, ms, wpm, min_active_ms);
        cells.push(ActivityCell {
            dow: dow as u32,
            hour: hour as u32,
            keystrokes: keys,
            active_ms: ms,
            wpm,
            qualified,
        });
        if ms > 0.0 {
            active_cells += 1;
        }
        dow_totals[dow] += keys;
        hour_totals[hour] += keys;
        if keys > max_keystrokes {
            max_keystrokes = keys;
            peak_keys = Some(index);
        }
        // Every cell counts toward the ceiling, so that faded cells still
        // show when none meets the minimum.
        if wpm > max_wpm {
            max_wpm = wpm;
        }
        if qualified {
            if peak_wpm.is_none_or(|p| wpm > cells[p].wpm) {
                peak_wpm = Some(index);
            }
            if lowest_wpm.is_none_or(|l| wpm < cells[l].wpm) {
                lowest_wpm = Some(index);
            }
        }
    }
    let cell = |index: Option<usize>| index.map(|i| cells[i].clone());
    let keystrokes_summary = KeystrokesSummary {
        total_keystrokes,
        active_ms: total_active,
        peak_cell: cell(peak_keys),
        most_frequent_dow: max_index(&dow_totals).map(|(dow, keystrokes)| DowTotal { dow, keystrokes }),
        most_frequent_hour: max_index(&hour_totals).map(|(hour, keystrokes)| HourTotal { hour, keystrokes }),
        active_cells,
    };
    let wpm_summary = WpmCellSummary {
        total_keystrokes,
        active_ms: total_active,
        overall_wpm: compute_wpm(total_keystrokes, total_active),
        peak_cell: cell(peak_wpm),
        lowest_cell: cell(lowest_wpm),
        active_cells,
    };
    ActivityGrid { cells, max_keystrokes, max_wpm, keystrokes_summary, wpm_summary }
}

fn dow_name(catalog: &Catalog, dow: u32) -> String {
    tr(catalog, &format!("analyze.activity.dow.{dow}"))
}

fn keys_context(catalog: &Catalog, locale: Locale, keystrokes: f64, total: f64) -> String {
    let share = format_share_percent(if total > 0.0 { keystrokes / total } else { 0.0 });
    tr_with(
        catalog,
        "analyze.activity.summary.keysContext",
        [("count", locale::number(locale, keystrokes).into()), ("share", share.into())],
    )
}

fn cell_item(
    catalog: &Catalog,
    label: &'static str,
    cell: Option<&ActivityCell>,
    context: impl FnOnce(&ActivityCell) -> String,
) -> SummaryItem {
    let Some(cell) = cell else { return SummaryItem::new(label, EMPTY_STAT_VALUE) };
    let value = format!("{} {}", dow_name(catalog, cell.dow), format_hour_label(cell.hour));
    SummaryItem::new(label, value).context(context(cell))
}

fn active_cells_item(label: &'static str, description: &'static str, cells: u32) -> SummaryItem {
    SummaryItem::new(label, format!("{cells} / {ACTIVITY_CELL_COUNT}")).description(description)
}

pub fn keystrokes_items(catalog: &Catalog, locale: Locale, summary: &KeystrokesSummary) -> Vec<SummaryItem> {
    let total = summary.total_keystrokes;
    let dow = summary.most_frequent_dow.as_ref();
    let hour = summary.most_frequent_hour.as_ref();
    let mut dow_item = SummaryItem::new(
        "analyze.activity.keystrokes.summary.mostFrequentDow",
        dow.map_or_else(|| EMPTY_STAT_VALUE.to_owned(), |d| dow_name(catalog, d.dow)),
    )
    .description("analyze.activity.keystrokes.summary.mostFrequentDowDesc");
    dow_item.context = dow.map(|d| keys_context(catalog, locale, d.keystrokes, total));
    let mut hour_item = SummaryItem::new(
        "analyze.activity.keystrokes.summary.mostFrequentHour",
        hour.map_or_else(|| EMPTY_STAT_VALUE.to_owned(), |h| format_hour_label(h.hour)),
    )
    .description("analyze.activity.keystrokes.summary.mostFrequentHourDesc");
    hour_item.context = hour.map(|h| keys_context(catalog, locale, h.keystrokes, total));
    vec![
        dow_item,
        hour_item,
        cell_item(catalog, "analyze.activity.keystrokes.summary.peakCell", summary.peak_cell.as_ref(), |c| {
            keys_context(catalog, locale, c.keystrokes, total)
        })
        .description("analyze.activity.keystrokes.summary.peakCellDesc"),
        active_cells_item(
            "analyze.activity.keystrokes.summary.activeCells",
            "analyze.activity.keystrokes.summary.activeCellsDesc",
            summary.active_cells,
        ),
    ]
}

pub fn wpm_cell_items(catalog: &Catalog, summary: &WpmCellSummary) -> Vec<SummaryItem> {
    let context = |c: &ActivityCell| {
        tr_with(catalog, "analyze.activity.summary.wpmContext", [("wpm", format_wpm(c.wpm).into())])
    };
    vec![
        SummaryItem::new("analyze.activity.wpm.summary.overallWpm", format_wpm(summary.overall_wpm)),
        cell_item(catalog, "analyze.activity.wpm.summary.peakCell", summary.peak_cell.as_ref(), context)
            .description("analyze.activity.wpm.summary.peakCellDesc"),
        cell_item(catalog, "analyze.activity.wpm.summary.lowestCell", summary.lowest_cell.as_ref(), context)
            .description("analyze.activity.wpm.summary.lowestCellDesc"),
        active_cells_item(
            "analyze.activity.wpm.summary.activeCells",
            "analyze.activity.wpm.summary.activeCellsDesc",
            summary.active_cells,
        ),
    ]
}

/// How a cell is painted.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CellAppearance {
    pub color: Color,
    pub opacity: f64,
    /// Below 1 desaturates a cell without enough typing to trust.
    pub saturation: f64,
}

/// The ceiling the grid's colours are relative to.
pub fn activity_peak(grid: &ActivityGrid, metric: ActivityMetric) -> f64 {
    if metric == ActivityMetric::Wpm { grid.max_wpm } else { grid.max_keystrokes }
}

/// The paint of a cell; `peak` is [`activity_peak`] of the grid. It reads no
/// text, so a view can paint every frame and word only the cell pointed at
/// ([`cell_title`]).
pub fn cell_appearance(cell: &ActivityCell, metric: ActivityMetric, peak: f64) -> CellAppearance {
    let painted = |opacity: f64, saturation: f64| {
        let none = peak == 0.0 || cell.keystrokes == 0.0;
        let color = Color::Token(if none { Token::SurfaceDim } else { Token::Accent });
        CellAppearance { color, opacity, saturation }
    };
    if cell.keystrokes == 0.0 {
        return painted(0.0, 1.0);
    }
    let (value, saturation) = if metric == ActivityMetric::Wpm {
        (cell.wpm, if cell.qualified { 1.0 } else { 0.35 })
    } else {
        (cell.keystrokes, 1.0)
    };
    painted(if peak == 0.0 { 0.0 } else { js::max(0.08, value / peak) }, saturation)
}

/// The text of a cell.
pub fn cell_title(
    catalog: &Catalog,
    locale: Locale,
    cell: &ActivityCell,
    metric: ActivityMetric,
    total_keystrokes: f64,
) -> String {
    let dow = dow_name(catalog, cell.dow);
    let hour = f64::from(cell.hour);
    if cell.keystrokes == 0.0 {
        return tr_with(
            catalog,
            "analyze.activity.cellTitle",
            [("dow", dow.into()), ("hour", hour.into()), ("keystrokes", 0.0.into())],
        );
    }
    if metric == ActivityMetric::Wpm {
        return tr_with(
            catalog,
            "analyze.activity.cellTitleWpm",
            [
                ("dow", dow.into()),
                ("hour", hour.into()),
                ("wpm", format_wpm(cell.wpm).into()),
                ("keystrokes", locale::number(locale, cell.keystrokes).into()),
                ("activeDuration", format_active_duration(cell.active_ms).into()),
            ],
        );
    }
    let share = if total_keystrokes > 0.0 { cell.keystrokes / total_keystrokes } else { 0.0 };
    tr_with(
        catalog,
        "analyze.activity.cellTitleWithShare",
        [
            ("dow", dow.into()),
            ("hour", hour.into()),
            ("keystrokes", locale::number(locale, cell.keystrokes).into()),
            ("share", format_share_percent(share).into()),
        ],
    )
}

/// The text under the colour ramp's high end.
pub fn activity_legend_high(catalog: &Catalog, locale: Locale, metric: ActivityMetric, peak: f64) -> String {
    if metric == ActivityMetric::Wpm {
        tr_with(catalog, "analyze.activity.legendHighWpm", [("wpm", format_wpm(peak).into())])
    } else {
        tr_with(catalog, "analyze.activity.legendHigh", [("count", locale::number(locale, peak).into())])
    }
}
