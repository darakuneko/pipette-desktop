// SPDX-License-Identifier: GPL-2.0-or-later
//! The Summary tab's today card and weekly report: the last seven days
//! against the seven before.

use pipette_i18n::Catalog;
use pipette_stats::format::format_active_duration;
use pipette_stats::locale::{self, Locale};
use pipette_stats::wpm::{compute_wpm, format_wpm};
use pipette_stats::{LocalZone, js};
use pipette_typing_analytics_db::DailySummary;
use serde::Serialize;

use crate::streak::{filter_daily_window, shift_local_date};
use crate::text::{tr, tr_with};
use crate::{EMPTY_STAT_VALUE, SummaryItem};

pub const REPORT_DAYS: i64 = 7;
/// Below this many keystrokes the previous week is not compared with.
pub const REPORT_MIN_SAMPLE_KEYSTROKES: f64 = 100.0;
/// A smaller change in percent is flat.
pub const REPORT_FLAT_TOLERANCE_PCT: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Trend {
    Up,
    Down,
    Flat,
}

impl Trend {
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Up => "↑",
            Self::Down => "↓",
            Self::Flat => "→",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyTotals {
    pub keystrokes: f64,
    pub active_ms: f64,
    pub active_days: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyDelta {
    pub change_pct: Option<f64>,
    pub trend: Trend,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyReport {
    pub current: WeeklyTotals,
    pub previous: WeeklyTotals,
    /// From the week's totals.
    pub current_wpm: f64,
    pub previous_wpm: f64,
    pub keystrokes_delta: WeeklyDelta,
    pub wpm_delta: WeeklyDelta,
    pub active_days_delta: WeeklyDelta,
}

fn sum_window(daily: &[DailySummary], from: &str, to: &str) -> WeeklyTotals {
    let mut totals = WeeklyTotals::default();
    for d in filter_daily_window(daily, from, to) {
        totals.keystrokes += d.keystrokes;
        totals.active_ms += d.active_ms;
        if d.keystrokes > 0.0 {
            totals.active_days += 1.0;
        }
    }
    totals
}

fn delta(current: f64, previous: f64, previous_keystrokes: f64) -> WeeklyDelta {
    if previous_keystrokes < REPORT_MIN_SAMPLE_KEYSTROKES {
        return WeeklyDelta { change_pct: None, trend: Trend::Flat };
    }
    if previous == 0.0 {
        return if current > 0.0 {
            WeeklyDelta { change_pct: None, trend: Trend::Up }
        } else {
            WeeklyDelta { change_pct: Some(0.0), trend: Trend::Flat }
        };
    }
    let pct = ((current - previous) / previous) * 100.0;
    let trend = if pct.abs() < REPORT_FLAT_TOLERANCE_PCT {
        Trend::Flat
    } else if pct > 0.0 {
        Trend::Up
    } else {
        Trend::Down
    };
    WeeklyDelta { change_pct: Some(pct), trend }
}

/// The report of the week that ends on the local date `today`.
pub fn compute_weekly_report(zone: &LocalZone, daily: &[DailySummary], today: &str) -> WeeklyReport {
    let current_from = shift_local_date(zone, today, -(REPORT_DAYS - 1));
    let previous_to = shift_local_date(zone, today, -REPORT_DAYS);
    let previous_from = shift_local_date(zone, today, -(REPORT_DAYS * 2 - 1));
    let current = sum_window(daily, &current_from, today);
    let previous = sum_window(daily, &previous_from, &previous_to);
    let current_wpm = compute_wpm(current.keystrokes, current.active_ms);
    let previous_wpm = compute_wpm(previous.keystrokes, previous.active_ms);
    let weight = previous.keystrokes;
    WeeklyReport {
        keystrokes_delta: delta(current.keystrokes, previous.keystrokes, weight),
        wpm_delta: delta(current_wpm, previous_wpm, weight),
        active_days_delta: delta(current.active_days, previous.active_days, weight),
        current,
        previous,
        current_wpm,
        previous_wpm,
    }
}

fn delta_context(catalog: &Catalog, delta: &WeeklyDelta) -> String {
    let glyph = delta.trend.glyph();
    match delta.change_pct {
        None => tr_with(catalog, "analyze.summary.weeklyReport.deltaInsufficient", [("glyph", glyph.into())]),
        Some(pct) => tr_with(
            catalog,
            "analyze.summary.weeklyReport.delta",
            [
                ("glyph", glyph.into()),
                ("sign", if pct > 0.0 { "+" } else { "" }.into()),
                ("pct", js::to_fixed(pct, 1).into()),
            ],
        ),
    }
}

fn positive_or_dash(value: f64, format: impl FnOnce(f64) -> String) -> String {
    if value > 0.0 { format(value) } else { EMPTY_STAT_VALUE.to_owned() }
}

pub fn weekly_report_items(catalog: &Catalog, locale: Locale, report: &WeeklyReport) -> Vec<SummaryItem> {
    let mut keystrokes = SummaryItem::new(
        "analyze.summary.weeklyReport.keystrokesLabel",
        locale::number(locale, report.current.keystrokes),
    )
    .context(delta_context(catalog, &report.keystrokes_delta));
    keystrokes.unit = Some(tr(catalog, "analyze.unit.keys"));
    let mut days = SummaryItem::new(
        "analyze.summary.weeklyReport.activeDaysLabel",
        js::number(report.current.active_days),
    )
    .context(delta_context(catalog, &report.active_days_delta));
    days.unit = Some(tr(catalog, "analyze.summary.weeklyReport.activeDaysUnit"));
    let previous_active = tr_with(
        catalog,
        "analyze.summary.weeklyReport.activeDurationContext",
        [("previous", format_active_duration(report.previous.active_ms).into())],
    );
    vec![
        keystrokes,
        SummaryItem::new(
            "analyze.summary.weeklyReport.wpmLabel",
            positive_or_dash(report.current_wpm, format_wpm),
        )
        .context(delta_context(catalog, &report.wpm_delta))
        .description("analyze.wpm.description"),
        SummaryItem::new(
            "analyze.summary.weeklyReport.activeDurationLabel",
            positive_or_dash(report.current.active_ms, format_active_duration),
        )
        .context(previous_active),
        days,
    ]
}

/// The cards of the local day `today`.
pub fn today_summary_items(
    catalog: &Catalog,
    locale: Locale,
    daily: &[DailySummary],
    today: &str,
) -> Vec<SummaryItem> {
    let entry = daily.iter().find(|d| d.date.as_deref() == Some(today));
    let keystrokes = entry.map_or(0.0, |d| d.keystrokes);
    let active_ms = entry.map_or(0.0, |d| d.active_ms);
    let mut keys = SummaryItem::new(
        "analyze.summary.today.keystrokesLabel",
        positive_or_dash(keystrokes, |v| locale::number(locale, v)),
    );
    keys.unit = Some(tr(catalog, "analyze.unit.keys"));
    vec![
        keys,
        SummaryItem::new(
            "analyze.summary.today.wpmLabel",
            positive_or_dash(compute_wpm(keystrokes, active_ms), format_wpm),
        )
        .description("analyze.wpm.description"),
        SummaryItem::new(
            "analyze.summary.today.activeDurationLabel",
            positive_or_dash(active_ms, format_active_duration),
        ),
    ]
}
