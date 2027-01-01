// SPDX-License-Identifier: GPL-2.0-or-later
//! The WPM tab: the trend over time and the hour-of-day bars.

use pipette_i18n::Catalog;
use pipette_stats::format::{
    WeightedSample, format_active_duration, format_date_time_ms, format_hour_label, weighted_median,
};
use pipette_stats::locale::{self, Locale};
use pipette_stats::wpm::{compute_wpm, format_wpm, is_wpm_qualified};
use pipette_stats::{LocalZone, RangeMs, benchmarks, js};
use pipette_typing_analytics_db::{MinuteStatsRow, PeakRecords};
use serde::Serialize;

use crate::bucket::{BucketedMinuteStats, bucket_minute_stats};
use crate::chart::{Axis, ReferenceLine, Tooltip, TooltipRow};
use crate::color::{Color, Token};
use crate::error_proxy::{BksRate, BksRateSummary};
use crate::text::tr;
use crate::{EMPTY_STAT_VALUE, SummaryItem};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WpmTimeSeriesSummary {
    pub total_keystrokes: f64,
    pub active_ms: f64,
    /// From the range's totals.
    pub overall_wpm: f64,
    pub peak_wpm: Option<f64>,
    pub lowest_wpm: Option<f64>,
    /// Weighted by keystrokes.
    pub weighted_median_wpm: Option<f64>,
}

/// The figures of the whole range; peak, lowest and median only from buckets
/// with `min_active_ms` of typing.
pub fn wpm_summary_from_buckets(buckets: &[BucketedMinuteStats], min_active_ms: f64) -> WpmTimeSeriesSummary {
    let mut total_keystrokes = 0.0;
    let mut active_ms = 0.0;
    let mut samples = Vec::new();
    let mut peak: Option<f64> = None;
    let mut lowest: Option<f64> = None;
    for b in buckets {
        total_keystrokes += b.keystrokes;
        active_ms += js::max(0.0, b.active_ms);
        if b.active_ms < min_active_ms || b.keystrokes <= 0.0 {
            continue;
        }
        let wpm = compute_wpm(b.keystrokes, b.active_ms);
        if !wpm.is_finite() || wpm <= 0.0 {
            continue;
        }
        samples.push(WeightedSample { value: wpm, weight: b.keystrokes });
        peak = Some(peak.map_or(wpm, |p| js::max(p, wpm)));
        lowest = Some(lowest.map_or(wpm, |l| js::min(l, wpm)));
    }
    WpmTimeSeriesSummary {
        total_keystrokes,
        active_ms,
        overall_wpm: compute_wpm(total_keystrokes, active_ms),
        peak_wpm: peak,
        lowest_wpm: lowest,
        weighted_median_wpm: weighted_median(&samples),
    }
}

pub fn wpm_summary(
    zone: &LocalZone,
    rows: &[MinuteStatsRow],
    range: RangeMs,
    bucket_ms: f64,
    min_active_ms: f64,
) -> WpmTimeSeriesSummary {
    wpm_summary_from_buckets(&bucket_minute_stats(zone, rows, range, bucket_ms), min_active_ms)
}

/// One hour of the day, 0 to 23.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourOfDayBin {
    pub hour: u32,
    pub keystrokes: f64,
    pub active_ms: f64,
    pub wpm: f64,
    pub qualified: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourOfDaySummary {
    pub total_keystrokes: f64,
    pub active_ms: f64,
    pub overall_wpm: f64,
    pub peak_hour: Option<HourOfDayBin>,
    pub lowest_hour: Option<HourOfDayBin>,
    /// Hours with any typing, whatever the threshold.
    pub active_hours: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HourOfDayWpm {
    /// Always 24.
    pub bins: Vec<HourOfDayBin>,
    pub summary: HourOfDaySummary,
}

pub fn build_hour_of_day_wpm(
    zone: &LocalZone,
    rows: &[MinuteStatsRow],
    range: RangeMs,
    min_active_ms: f64,
) -> HourOfDayWpm {
    let mut keystrokes = [0.0; 24];
    let mut active = [0.0; 24];
    let mut total_keystrokes = 0.0;
    let mut total_active = 0.0;
    for row in rows {
        if !range.contains(row.minute_ms) || row.keystrokes <= 0.0 {
            continue;
        }
        let Some(hour) = zone.parts(row.minute_ms).map(|p| p.hour as usize).filter(|&h| h < 24) else {
            continue;
        };
        let ms = js::max(0.0, row.active_ms);
        keystrokes[hour] += row.keystrokes;
        active[hour] += ms;
        total_keystrokes += row.keystrokes;
        total_active += ms;
    }
    let bins: Vec<HourOfDayBin> = (0..24)
        .map(|hour| {
            let (keys, ms) = (keystrokes[hour], active[hour]);
            let wpm = compute_wpm(keys, ms);
            HourOfDayBin {
                hour: hour as u32,
                keystrokes: keys,
                active_ms: ms,
                wpm,
                qualified: is_wpm_qualified(keys, ms, wpm, min_active_ms),
            }
        })
        .collect();
    let mut peak: Option<&HourOfDayBin> = None;
    let mut lowest: Option<&HourOfDayBin> = None;
    let mut active_hours = 0;
    for bin in &bins {
        if bin.active_ms > 0.0 {
            active_hours += 1;
        }
        if !bin.qualified {
            continue;
        }
        if peak.is_none_or(|p| bin.wpm > p.wpm) {
            peak = Some(bin);
        }
        if lowest.is_none_or(|l| bin.wpm < l.wpm) {
            lowest = Some(bin);
        }
    }
    let summary = HourOfDaySummary {
        total_keystrokes,
        active_ms: total_active,
        overall_wpm: compute_wpm(total_keystrokes, total_active),
        peak_hour: peak.cloned(),
        lowest_hour: lowest.cloned(),
        active_hours,
    };
    HourOfDayWpm { bins, summary }
}

fn one_decimal(v: f64) -> f64 {
    js::round(v * 10.0) / 10.0
}

/// A point of the trend chart, rounded to one decimal.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WpmPoint {
    pub bucket_start_ms: f64,
    pub wpm: f64,
    /// `None` leaves a gap the line bridges.
    pub bks_percent: Option<f64>,
}

pub fn wpm_series(buckets: &[BucketedMinuteStats], bks: &BksRate) -> Vec<WpmPoint> {
    buckets
        .iter()
        .zip(bks.percents_at(buckets.iter().map(|b| b.bucket_start_ms)))
        .map(|(b, percent)| WpmPoint {
            bucket_start_ms: b.bucket_start_ms,
            wpm: one_decimal(compute_wpm(b.keystrokes, b.active_ms)),
            bks_percent: percent.map(one_decimal),
        })
        .collect()
}

/// The population average line of the trend chart.
pub fn wpm_reference_line(catalog: &Catalog) -> ReferenceLine {
    ReferenceLine::new(benchmarks::BENCHMARK_WPM.mean, tr(catalog, "analyze.benchmark.referenceLineLabel"))
}

/// The WPM axis of the trend chart over the shown values.
pub fn wpm_axis(series: &[WpmPoint], show_wpm: bool, show_benchmark: bool) -> Option<Axis> {
    let values = series.iter().filter(|_| show_wpm).map(|p| p.wpm);
    Axis::from_zero(values.chain(show_benchmark.then_some(benchmarks::BENCHMARK_WPM.mean)), true)
}

/// The Backspace axis on the right, in percent.
pub fn bks_axis(series: &[WpmPoint]) -> Option<Axis> {
    Axis::from_zero(series.iter().filter_map(|p| p.bks_percent), true)
}

/// The tooltip of a point; `header` is its axis label.
pub fn wpm_point_tooltip(catalog: &Catalog, header: String, point: &WpmPoint) -> Tooltip {
    let bks =
        point.bks_percent.map_or_else(|| EMPTY_STAT_VALUE.to_owned(), |v| format!("{}%", js::to_fixed(v, 1)));
    Tooltip {
        header: Some(header),
        rows: vec![
            TooltipRow::new(tr(catalog, "analyze.wpm.legend"), js::number(point.wpm)),
            TooltipRow::new(tr(catalog, "analyze.wpm.errorProxy.legend"), bks),
        ],
        footer: None,
    }
}

/// A bar of the hour-of-day chart.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourBar {
    pub hour: u32,
    pub label: String,
    pub wpm: f64,
    pub color: Color,
    pub tooltip: Tooltip,
}

pub fn hour_of_day_bars(catalog: &Catalog, locale: Locale, bins: &[HourOfDayBin]) -> Vec<HourBar> {
    bins.iter()
        .map(|b| {
            let wpm = one_decimal(b.wpm);
            let label = format_hour_label(b.hour);
            let value = format!(
                "{} WPM — {} {} / {}",
                format_wpm(wpm),
                locale::number(locale, b.keystrokes),
                tr(catalog, "analyze.unit.keys"),
                format_active_duration(b.active_ms),
            );
            HourBar {
                hour: b.hour,
                wpm,
                color: Color::Token(if b.qualified { Token::Accent } else { Token::SurfaceDim }),
                tooltip: Tooltip {
                    header: Some(label.clone()),
                    rows: vec![TooltipRow::new(tr(catalog, "analyze.wpm.timeOfDay.tooltipLabel"), value)],
                    footer: None,
                },
                label,
            }
        })
        .collect()
}

fn or_dash(value: Option<String>) -> String {
    value.unwrap_or_else(|| EMPTY_STAT_VALUE.to_owned())
}

/// The stat cards under the trend chart.
pub fn wpm_time_series_items(
    zone: &LocalZone,
    locale: Locale,
    summary: &WpmTimeSeriesSummary,
    bks: Option<&BksRateSummary>,
    peaks: Option<&PeakRecords>,
) -> Vec<SummaryItem> {
    let peak = |label: &'static str, value: Option<String>, context: Option<String>| {
        let mut item = SummaryItem::new(label, or_dash(value));
        item.context = context;
        item
    };
    let at = |ms: f64| format_date_time_ms(zone, ms);
    let top = peaks.and_then(|p| p.peak_wpm.as_ref());
    let low = peaks.and_then(|p| p.lowest_wpm.as_ref());
    let minute = peaks.and_then(|p| p.peak_keystrokes_per_min.as_ref());
    let day = peaks.and_then(|p| p.peak_keystrokes_per_day.as_ref());
    let mut items = vec![
        peak(
            "analyze.wpm.timeSeries.summary.peakWpm",
            top.map(|p| format_wpm(p.value)),
            top.map(|p| at(p.at_ms)),
        ),
        peak(
            "analyze.wpm.timeSeries.summary.lowestWpm",
            low.map(|p| format_wpm(p.value)),
            low.map(|p| at(p.at_ms)),
        ),
        SummaryItem::new("analyze.wpm.timeSeries.summary.overallWpm", format_wpm(summary.overall_wpm)),
        SummaryItem::new(
            "analyze.wpm.timeSeries.summary.weightedMedianWpm",
            or_dash(summary.weighted_median_wpm.map(format_wpm)),
        ),
        SummaryItem::new(
            "analyze.wpm.timeSeries.summary.totalKeystrokes",
            locale::number(locale, summary.total_keystrokes),
        ),
        SummaryItem::new(
            "analyze.wpm.timeSeries.summary.activeDuration",
            format_active_duration(summary.active_ms),
        ),
        peak(
            "analyze.peak.peakKeystrokesPerMin",
            minute.map(|p| locale::number(locale, p.value)),
            minute.map(|p| at(p.at_ms)),
        ),
        peak(
            "analyze.peak.peakKeystrokesPerDay",
            day.map(|p| locale::number(locale, p.value)),
            day.and_then(|p| p.day.clone()),
        ),
    ];
    if let Some(bks) = bks {
        items.push(SummaryItem::new(
            "analyze.wpm.timeSeries.summary.totalBackspaces",
            locale::number(locale, bks.total_backspaces),
        ));
        items.push(
            SummaryItem::new(
                "analyze.wpm.timeSeries.summary.overallBksPercent",
                or_dash(bks.overall_bks_percent.map(|v| format!("{}%", js::to_fixed(v, 1)))),
            )
            .description("analyze.wpm.timeSeries.summary.overallBksPercentDesc"),
        );
    }
    items
}

/// The stat cards under the hour-of-day chart.
pub fn hour_of_day_items(locale: Locale, summary: &HourOfDaySummary) -> Vec<SummaryItem> {
    let hour = |bin: &Option<HourOfDayBin>| {
        or_dash(bin.as_ref().map(|b| format!("{} ({} WPM)", format_hour_label(b.hour), format_wpm(b.wpm))))
    };
    vec![
        SummaryItem::new(
            "analyze.wpm.timeOfDay.summary.totalKeystrokes",
            locale::number(locale, summary.total_keystrokes),
        ),
        SummaryItem::new(
            "analyze.wpm.timeOfDay.summary.activeDuration",
            format_active_duration(summary.active_ms),
        ),
        SummaryItem::new("analyze.wpm.timeOfDay.summary.overallWpm", format_wpm(summary.overall_wpm)),
        SummaryItem::new("analyze.wpm.timeOfDay.summary.peakHour", hour(&summary.peak_hour))
            .description("analyze.wpm.timeOfDay.summary.peakHourDesc"),
        SummaryItem::new("analyze.wpm.timeOfDay.summary.lowestHour", hour(&summary.lowest_hour))
            .description("analyze.wpm.timeOfDay.summary.lowestHourDesc"),
        SummaryItem::new(
            "analyze.wpm.timeOfDay.summary.activeHours",
            format!("{} / 24", summary.active_hours),
        )
        .description("analyze.wpm.timeOfDay.summary.activeHoursDesc"),
    ]
}
