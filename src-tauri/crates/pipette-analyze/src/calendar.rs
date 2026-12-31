// SPDX-License-Identifier: GPL-2.0-or-later
//! The activity calendar: a column per week, a row per day of the week, with
//! blanks before the first and after the last day. Dates are local
//! `YYYY-MM-DD`; sessions count on the day they started.

use std::collections::HashMap;

use pipette_i18n::Catalog;
use pipette_stats::format::{format_active_duration, format_share_percent};
use pipette_stats::locale::{self, Locale};
use pipette_stats::wpm::{compute_wpm, format_wpm};
use pipette_stats::{LocalZone, js};
use pipette_typing_analytics_db::{DailySummary, SessionRow};
use serde::Serialize;

use crate::filters::{ActivityMetric, CalendarNormalization};
use crate::streak::{parse_local_date, shift_local_date, to_local_date};
use crate::text::{tr, tr_with};
use crate::{EMPTY_STAT_VALUE, SummaryItem};

/// 0 is Sunday.
pub const CALENDAR_DOW_COUNT: usize = 7;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarCell {
    pub date: String,
    pub dow: u32,
    pub week_index: u32,
    pub value: f64,
    /// 0 to 1, 0 for a day without a value.
    pub intensity: f64,
    pub qualified: bool,
    pub active_ms: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSummary {
    pub value_metric: ActivityMetric,
    pub total_days: u32,
    pub active_days: u32,
    pub total_value: f64,
    pub peak_date: Option<String>,
    pub peak_value: f64,
    pub avg_per_active_day: f64,
    pub total_active_ms: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthLabel {
    pub year: i64,
    /// 1 to 12.
    pub month: i64,
    pub week_index: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarGrid {
    /// `weeks[week][dow]`, `None` for the blanks.
    pub weeks: Vec<Vec<Option<CalendarCell>>>,
    pub week_count: u32,
    pub month_labels: Vec<MonthLabel>,
    pub summary: CalendarSummary,
}

impl CalendarGrid {
    /// The day cells in date order.
    pub fn cells(&self) -> impl Iterator<Item = &CalendarCell> {
        self.weeks.iter().flatten().flatten()
    }
}

pub struct CalendarInput<'a> {
    pub daily: &'a [DailySummary],
    pub sessions: &'a [SessionRow],
    /// The first and last day shown.
    pub date_from_iso: &'a str,
    pub date_to_iso: &'a str,
    pub value_metric: ActivityMetric,
    pub normalization: CalendarNormalization,
}

/// The days of an inclusive range, none for malformed or reversed ends.
fn inclusive_days(zone: &LocalZone, from: &str, to: &str) -> usize {
    let (Some(a), Some(b)) = (parse_local_date(zone, from), parse_local_date(zone, to)) else { return 0 };
    let diff = js::round((b - a) / 86_400_000.0);
    if diff < 0.0 || !diff.is_finite() { 0 } else { diff as usize + 1 }
}

pub fn build_calendar_grid(zone: &LocalZone, input: &CalendarInput<'_>) -> CalendarGrid {
    let metric = input.value_metric;
    let (from, to) = (input.date_from_iso, input.date_to_iso);
    let total_days = inclusive_days(zone, from, to);
    let mut summary = CalendarSummary {
        value_metric: metric,
        total_days: total_days as u32,
        active_days: 0,
        total_value: 0.0,
        peak_date: None,
        peak_value: 0.0,
        avg_per_active_day: 0.0,
        total_active_ms: 0.0,
    };
    if total_days == 0 {
        return CalendarGrid { weeks: Vec::new(), week_count: 0, month_labels: Vec::new(), summary };
    }
    let in_range = |date: &str| date >= from && date <= to;
    // Keystrokes and active time by date.
    let mut daily: HashMap<&str, (f64, f64)> = HashMap::new();
    for row in input.daily {
        let Some(date) = row.date.as_deref().filter(|d| in_range(d)) else { continue };
        let active = js::max(0.0, row.active_ms);
        daily
            .entry(date)
            .and_modify(|d| {
                d.0 += row.keystrokes;
                d.1 += active;
            })
            .or_insert((row.keystrokes, active));
    }
    let mut sessions: HashMap<String, f64> = HashMap::new();
    if metric == ActivityMetric::Sessions {
        for row in input.sessions.iter().filter(|r| r.start_ms.is_finite()) {
            let date = to_local_date(zone, row.start_ms);
            if in_range(&date) {
                *sessions.entry(date).or_insert(0.0) += 1.0;
            }
        }
    }

    let leading =
        parse_local_date(zone, from).and_then(|ms| zone.parts(ms)).map_or(0, |p| p.weekday as usize);
    let week_count = (leading + total_days).div_ceil(CALENDAR_DOW_COUNT);
    let mut weeks: Vec<Vec<Option<CalendarCell>>> = vec![vec![None; CALENDAR_DOW_COUNT]; week_count];
    let mut week_sums = vec![0.0; week_count];
    let mut month_labels: Vec<MonthLabel> = Vec::new();
    let mut date = from.to_owned();
    for i in 0..total_days {
        let offset = leading + i;
        let (week, dow) = (offset / CALENDAR_DOW_COUNT, offset % CALENDAR_DOW_COUNT);
        let day = daily.get(date.as_str()).copied();
        let (value, active_ms) = match metric {
            ActivityMetric::Sessions => (sessions.get(&date).copied().unwrap_or(0.0), 0.0),
            ActivityMetric::Keystrokes => day.unwrap_or((0.0, 0.0)),
            ActivityMetric::Wpm => day.map_or((0.0, 0.0), |(keys, ms)| (compute_wpm(keys, ms), ms)),
        };
        let qualified = value > 0.0;
        if qualified {
            summary.active_days += 1;
            summary.total_value += value;
            week_sums[week] += value;
            if value > summary.peak_value {
                summary.peak_value = value;
                summary.peak_date = Some(date.clone());
            }
        }
        summary.total_active_ms += active_ms;
        if let Some(p) = parse_local_date(zone, &date).and_then(|ms| zone.parts(ms))
            && month_labels.last().is_none_or(|m| (m.year, m.month) != (p.year, p.month))
        {
            month_labels.push(MonthLabel { year: p.year, month: p.month, week_index: week as u32 });
        }
        weeks[week][dow] = Some(CalendarCell {
            date: date.clone(),
            dow: dow as u32,
            week_index: week as u32,
            value,
            intensity: 0.0,
            qualified,
            active_ms,
        });
        date = shift_local_date(zone, &date, 1);
    }

    for (week, cells) in weeks.iter_mut().enumerate() {
        for cell in cells.iter_mut().flatten().filter(|c| c.qualified) {
            let denominator = match input.normalization {
                CalendarNormalization::ShareOfWeekly => week_sums[week],
                CalendarNormalization::ShareOfTotal => summary.total_value,
                CalendarNormalization::Absolute => summary.peak_value,
            };
            cell.intensity = intensity(cell.value, denominator);
        }
    }
    if summary.active_days > 0 {
        summary.avg_per_active_day = summary.total_value / f64::from(summary.active_days);
    }
    CalendarGrid { weeks, week_count: week_count as u32, month_labels, summary }
}

fn intensity(value: f64, denominator: f64) -> f64 {
    if !value.is_finite() || value <= 0.0 || !denominator.is_finite() || denominator <= 0.0 {
        return 0.0;
    }
    let t = value / denominator;
    if !t.is_finite() || t <= 0.0 { 0.0 } else { t.min(1.0) }
}

/// The visible window of the calendar.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarWindow {
    pub date_from_iso: String,
    pub date_to_iso: String,
    /// The local midnight of the first day, for the session query.
    pub from_ms: f64,
    /// The local midnight after the last month.
    pub to_ms: f64,
}

/// `YYYY-MM` with a month from 01 to 12.
pub(crate) fn parse_month(text: &str) -> Option<(i64, i64)> {
    let (year, month) = text.split_once('-')?;
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(year, 4) || !digits(month, 2) {
        return None;
    }
    let month: i64 = month.parse().ok()?;
    (1..=12).contains(&month).then_some((year.parse().ok()?, month))
}

/// The `months_to_show` months ending at `end_month_iso` (the current month
/// for malformed text), not past today unless one month is shown.
pub fn calendar_window(
    zone: &LocalZone,
    months_to_show: u32,
    end_month_iso: &str,
    now_ms: f64,
) -> CalendarWindow {
    let now = zone.parts(now_ms);
    let (year, month) =
        parse_month(end_month_iso).or_else(|| now.map(|p| (p.year, p.month))).unwrap_or((1970, 1));
    let start = zone.time_ms(year, month - 1 - (i64::from(months_to_show) - 1), 1, 0, 0);
    let next_month = zone.time_ms(year, month, 1, 0, 0);
    let last_day = zone.time_ms(year, month, 0, 0, 0);
    let today = to_local_date(zone, now_ms);
    let today_ms = parse_local_date(zone, &today).unwrap_or(now_ms);
    let visible_end = if months_to_show == 1 { last_day } else { js::min(last_day, today_ms) };
    CalendarWindow {
        date_from_iso: to_local_date(zone, start),
        date_to_iso: to_local_date(zone, if visible_end >= start { visible_end } else { start }),
        from_ms: start,
        to_ms: next_month,
    }
}

/// Whether there is data before and after the window to move to; nothing is
/// shown past the current month.
pub fn calendar_navigation(
    zone: &LocalZone,
    daily: &[DailySummary],
    window: &CalendarWindow,
    end_month_iso: &str,
    now_ms: f64,
) -> (bool, bool) {
    let dates = || daily.iter().filter_map(|d| d.date.as_deref());
    let previous = dates().any(|d| d < window.date_from_iso.as_str());
    let current_month = crate::streak::to_local_month(zone, now_ms);
    let next = end_month_iso < current_month.as_str() && dates().any(|d| d > window.date_to_iso.as_str());
    (previous, next)
}

/// The label over each month's first column; the year shows on the first and
/// where it changes.
pub fn month_label_texts(catalog: &Catalog, labels: &[MonthLabel]) -> Vec<String> {
    labels
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let short = tr(catalog, &format!("analyze.activity.calendar.monthShort.{}", m.month));
            if i == 0 || labels[i - 1].year != m.year {
                tr_with(
                    catalog,
                    "analyze.activity.calendar.monthShortYear",
                    [("year", (m.year as f64).into()), ("monthShort", short.into())],
                )
            } else {
                short
            }
        })
        .collect()
}

pub fn calendar_cell_tooltip(
    catalog: &Catalog,
    locale: Locale,
    cell: &CalendarCell,
    metric: ActivityMetric,
) -> String {
    let date = cell.date.replace('-', "/");
    let active = format_active_duration(cell.active_ms);
    if !cell.qualified {
        return tr_with(catalog, "analyze.activity.calendar.cellTooltipEmpty", [("date", date.into())]);
    }
    match metric {
        ActivityMetric::Wpm => tr_with(
            catalog,
            "analyze.activity.calendar.cellTooltipWpm",
            [
                ("date", date.into()),
                ("wpm", format_wpm(cell.value).into()),
                ("activeDuration", active.into()),
            ],
        ),
        ActivityMetric::Sessions => tr_with(
            catalog,
            "analyze.activity.calendar.cellTooltipSessions",
            [("date", date.into()), ("count", locale::number(locale, cell.value).into())],
        ),
        ActivityMetric::Keystrokes => tr_with(
            catalog,
            "analyze.activity.calendar.cellTooltipKeystrokes",
            [
                ("date", date.into()),
                ("keystrokes", locale::number(locale, cell.value).into()),
                ("activeDuration", active.into()),
            ],
        ),
    }
}

/// The stat cards under the calendar; none without a day.
pub fn calendar_items(catalog: &Catalog, locale: Locale, summary: &CalendarSummary) -> Vec<SummaryItem> {
    if summary.total_days == 0 {
        return Vec::new();
    }
    let wpm = summary.value_metric == ActivityMetric::Wpm;
    let share = f64::from(summary.active_days) / f64::from(summary.total_days);
    let peak_date =
        summary.peak_date.as_ref().map_or_else(|| EMPTY_STAT_VALUE.to_owned(), |d| d.replace('-', "/"));
    let format = |value: f64| if wpm { format_wpm(value) } else { locale::number(locale, value) };
    let total = if wpm {
        let mean =
            if summary.active_days == 0 { 0.0 } else { summary.total_value / f64::from(summary.active_days) };
        format_wpm(mean)
    } else {
        locale::number(locale, summary.total_value)
    };
    let average = if wpm {
        format_wpm(summary.avg_per_active_day)
    } else {
        locale::rounded(locale, summary.avg_per_active_day)
    };
    let total_label = if wpm {
        "analyze.activity.calendar.summary.avgWpm"
    } else {
        "analyze.activity.calendar.summary.total"
    };
    let active = tr_with(
        catalog,
        "analyze.activity.calendar.summary.activeDaysValue",
        [
            ("active", f64::from(summary.active_days).into()),
            ("total", f64::from(summary.total_days).into()),
            ("share", format_share_percent(share).into()),
        ],
    );
    vec![
        SummaryItem::new(total_label, total),
        SummaryItem::new("analyze.activity.calendar.summary.activeDays", active),
        SummaryItem::new(
            "analyze.activity.calendar.summary.peak",
            format!("{peak_date} ({})", format(summary.peak_value)),
        ),
        SummaryItem::new("analyze.activity.calendar.summary.avg", average),
    ]
}
