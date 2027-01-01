// SPDX-License-Identifier: GPL-2.0-or-later
//! The Interval tab: the quartiles over time and the interval histogram.
//!
//! Only the quartiles of each minute are stored, so the histogram counts each
//! minute as four samples (min, p25, p50, p75) of a quarter of its
//! keystrokes. The maximum is left out, as it picks up idle time; it is the
//! longest pause.

use pipette_i18n::Catalog;
use pipette_stats::format::{WeightedSample, format_date_time_ms, format_share_percent, weighted_median};
use pipette_stats::locale::{self, Locale};
use pipette_stats::{LocalZone, RangeMs, benchmarks, js};
use pipette_typing_analytics_db::{MinuteStatsRow, PeakRecords};
use serde::Serialize;

use crate::bucket::{BucketedMinuteStats, fold};
use crate::chart::{Axis, ReferenceLine, Tooltip, TooltipRow};
use crate::color::{CHART_CYAN_SERIES_COLOR, Color, Token};
use crate::filters::IntervalUnit;
use crate::text::tr;
use crate::{EMPTY_STAT_VALUE, SummaryItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RhythmBand {
    Fast,
    Normal,
    Slow,
    Pause,
}

impl RhythmBand {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Normal => "normal",
            Self::Slow => "slow",
            Self::Pause => "pause",
        }
    }

    pub fn color(self) -> Color {
        Color::Token(match self {
            Self::Fast => Token::Success,
            Self::Normal => Token::AccentHover,
            Self::Slow => Token::Warning,
            Self::Pause => Token::Danger,
        })
    }
}

/// The band of an interval: below 200 ms, 500 ms, 2 s, and the rest.
pub fn rhythm_band_for_ms(ms: f64) -> RhythmBand {
    if ms < 200.0 {
        RhythmBand::Fast
    } else if ms < 500.0 {
        RhythmBand::Normal
    } else if ms < 2_000.0 {
        RhythmBand::Slow
    } else {
        RhythmBand::Pause
    }
}

/// Id, lower edge and exclusive upper edge of the histogram's bins.
const BINS: [(&str, f64, Option<f64>); 9] = [
    ("lt50", 0.0, Some(50.0)),
    ("50to100", 50.0, Some(100.0)),
    ("100to200", 100.0, Some(200.0)),
    ("200to500", 200.0, Some(500.0)),
    ("500to1000", 500.0, Some(1000.0)),
    ("1000to2000", 1000.0, Some(2000.0)),
    ("2000to5000", 2000.0, Some(5000.0)),
    ("5000to10000", 5000.0, Some(10000.0)),
    ("gt10000", 10000.0, None),
];

/// The bin of an interval; negative values go to the first.
pub fn find_bin_index(ms: f64) -> usize {
    pipette_stats::format::find_bucket_index(&BINS, |bin| bin.2, ms)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntervalBin {
    /// The last part of `analyze.interval.bin.*`.
    pub id: &'static str,
    pub from_ms: f64,
    /// `None` for the open top bin.
    pub to_ms: Option<f64>,
    pub weight: f64,
    pub share: f64,
    pub band: RhythmBand,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RhythmSummary {
    pub total_keystrokes: f64,
    /// The keystroke-weighted median of the minutes' p50.
    #[serde(rename = "weightedMedianP50Ms")]
    pub weighted_median_p50_ms: Option<f64>,
    pub fast_share: f64,
    pub normal_share: f64,
    pub slow_share: f64,
    pub pause_share: f64,
    pub longest_pause_ms: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntervalHistogram {
    pub bins: Vec<IntervalBin>,
    pub total_weight: f64,
    pub summary: RhythmSummary,
}

pub fn build_interval_histogram(rows: &[MinuteStatsRow], range: RangeMs) -> IntervalHistogram {
    let mut weights = [0.0; BINS.len()];
    let mut total_keystrokes = 0.0;
    let mut longest: Option<f64> = None;
    let mut samples = Vec::new();
    for r in rows {
        if !range.contains(r.minute_ms) || r.keystrokes <= 1.0 {
            continue;
        }
        let quartiles = [r.interval_min_ms, r.interval_p25_ms, r.interval_p50_ms, r.interval_p75_ms];
        if quartiles.iter().all(Option::is_none) {
            continue;
        }
        total_keystrokes += r.keystrokes;
        let per_sample = r.keystrokes / 4.0;
        for q in quartiles.into_iter().flatten() {
            weights[find_bin_index(q)] += per_sample;
        }
        if let Some(p50) = r.interval_p50_ms {
            samples.push(WeightedSample { value: p50, weight: r.keystrokes });
        }
        fold(&mut longest, r.interval_max_ms, js::max);
    }
    let total_weight = weights.iter().fold(0.0, |a, b| a + b);
    // Fast, normal, slow, pause.
    let mut bands = [0.0; 4];
    let bins = BINS
        .iter()
        .zip(weights)
        .map(|(&(id, from_ms, to_ms), weight)| {
            let band = rhythm_band_for_ms(from_ms);
            bands[band as usize] += weight;
            let share = if total_weight > 0.0 { weight / total_weight } else { 0.0 };
            IntervalBin { id, from_ms, to_ms, weight, share, band }
        })
        .collect();
    let [fast, normal, slow, pause] = bands.map(|v| if total_weight > 0.0 { v / total_weight } else { 0.0 });
    let summary = RhythmSummary {
        total_keystrokes,
        weighted_median_p50_ms: weighted_median(&samples),
        fast_share: fast,
        normal_share: normal,
        slow_share: slow,
        pause_share: pause,
        longest_pause_ms: longest,
    };
    IntervalHistogram { bins, total_weight, summary }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntervalTimeSeriesSummary {
    pub total_keystrokes: f64,
    pub active_ms: f64,
    #[serde(rename = "weightedMedianP50Ms")]
    pub weighted_median_p50_ms: Option<f64>,
    pub shortest_interval_ms: Option<f64>,
    pub longest_pause_ms: Option<f64>,
}

pub fn build_interval_time_series_summary(
    rows: &[MinuteStatsRow],
    range: RangeMs,
) -> IntervalTimeSeriesSummary {
    let mut total_keystrokes = 0.0;
    let mut active_ms = 0.0;
    let mut shortest: Option<f64> = None;
    let mut longest: Option<f64> = None;
    let mut samples = Vec::new();
    for r in rows {
        if !range.contains(r.minute_ms) || r.keystrokes <= 0.0 {
            continue;
        }
        total_keystrokes += r.keystrokes;
        active_ms += js::max(0.0, r.active_ms);
        fold(&mut shortest, r.interval_min_ms, js::min);
        fold(&mut longest, r.interval_max_ms, js::max);
        if let Some(p50) = r.interval_p50_ms {
            samples.push(WeightedSample { value: p50, weight: r.keystrokes });
        }
    }
    IntervalTimeSeriesSummary {
        total_keystrokes,
        active_ms,
        weighted_median_p50_ms: weighted_median(&samples),
        shortest_interval_ms: shortest,
        longest_pause_ms: longest,
    }
}

/// The five lines of the trend chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Quartile {
    Min,
    P25,
    P50,
    P75,
    Max,
}

impl Quartile {
    pub const ALL: [Self; 5] = [Self::Min, Self::P25, Self::P50, Self::P75, Self::Max];

    /// The last part of `analyze.interval.legend.*` and `.description.*`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Min => "min",
            Self::P25 => "p25",
            Self::P50 => "p50",
            Self::P75 => "p75",
            Self::Max => "max",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::Min => Color::Token(Token::Success),
            Self::P25 => Color::Rgba(CHART_CYAN_SERIES_COLOR),
            Self::P50 => Color::Token(Token::AccentHover),
            Self::P75 => Color::Token(Token::Warning),
            Self::Max => Color::Token(Token::Danger),
        }
    }
}

/// A point of the trend chart, whole milliseconds of at least 1 for the
/// logarithmic axis.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntervalPoint {
    pub bucket_start_ms: f64,
    pub min: Option<f64>,
    pub p25: Option<f64>,
    pub p50: Option<f64>,
    pub p75: Option<f64>,
    pub max: Option<f64>,
}

impl IntervalPoint {
    pub fn value(&self, quartile: Quartile) -> Option<f64> {
        match quartile {
            Quartile::Min => self.min,
            Quartile::P25 => self.p25,
            Quartile::P50 => self.p50,
            Quartile::P75 => self.p75,
            Quartile::Max => self.max,
        }
    }
}

pub fn interval_series(buckets: &[BucketedMinuteStats]) -> Vec<IntervalPoint> {
    let clamp = |v: Option<f64>| v.map(|v| js::max(1.0, js::round(v)));
    buckets
        .iter()
        .map(|b| IntervalPoint {
            bucket_start_ms: b.bucket_start_ms,
            min: clamp(b.interval_min_ms),
            p25: clamp(b.interval_p25_ms),
            p50: clamp(b.interval_p50_ms),
            p75: clamp(b.interval_p75_ms),
            max: clamp(b.interval_max_ms),
        })
        .collect()
}

/// The logarithmic axis over the shown lines, in ms whatever the unit.
pub fn interval_axis(series: &[IntervalPoint], shown: &[Quartile], show_benchmark: bool) -> Option<Axis> {
    let values = series.iter().flat_map(|p| shown.iter().filter_map(|&q| p.value(q)));
    Axis::log(values.chain(show_benchmark.then_some(benchmarks::BENCHMARK_IKI_MS.mean)))
}

pub fn interval_tick_label(ms: f64, unit: IntervalUnit) -> String {
    match unit {
        IntervalUnit::Sec => js::number(ms / 1000.0),
        IntervalUnit::Ms => js::number(ms),
    }
}

pub fn interval_axis_title(unit: IntervalUnit) -> &'static str {
    match unit {
        IntervalUnit::Sec => "sec (log)",
        IntervalUnit::Ms => "ms (log)",
    }
}

pub fn interval_reference_line(catalog: &Catalog) -> ReferenceLine {
    ReferenceLine::new(benchmarks::BENCHMARK_IKI_MS.mean, tr(catalog, "analyze.benchmark.referenceLineLabel"))
}

/// The tooltip of a point over the shown lines that have a value.
pub fn interval_point_tooltip(
    catalog: &Catalog,
    header: String,
    point: &IntervalPoint,
    shown: &[Quartile],
    unit: IntervalUnit,
) -> Tooltip {
    let rows = shown
        .iter()
        .filter_map(|&q| {
            let v = point.value(q)?;
            let value = match unit {
                IntervalUnit::Sec => format!("{} s", js::to_fixed(v / 1000.0, 3)),
                IntervalUnit::Ms => format!("{} ms", js::number(v)),
            };
            Some(TooltipRow::new(tr(catalog, &format!("analyze.interval.legend.{}", q.as_str())), value))
        })
        .collect();
    Tooltip { header: Some(header), rows, footer: None }
}

/// `1.23 s`, `0.235 s` below a second, or `235 ms`.
pub fn format_interval_value(ms: f64, unit: IntervalUnit) -> String {
    if !ms.is_finite() {
        return EMPTY_STAT_VALUE.to_owned();
    }
    match unit {
        IntervalUnit::Sec => format!("{} s", js::to_fixed(ms / 1000.0, if ms >= 1000.0 { 2 } else { 3 })),
        IntervalUnit::Ms => format!("{} ms", js::number(js::round(ms))),
    }
}

fn format_share(v: f64) -> String {
    if !v.is_finite() {
        return EMPTY_STAT_VALUE.to_owned();
    }
    format!("{}%", format_share_percent(v))
}

/// A bar of the histogram.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntervalBar {
    pub id: &'static str,
    pub label: String,
    pub weight: f64,
    pub color: Color,
    pub tooltip: Tooltip,
}

pub fn interval_bars(catalog: &Catalog, locale: Locale, histogram: &IntervalHistogram) -> Vec<IntervalBar> {
    histogram
        .bins
        .iter()
        .map(|b| {
            let label = tr(catalog, &format!("analyze.interval.bin.{}", b.id));
            let value = format!("{} ({})", locale::rounded(locale, b.weight), format_share(b.share));
            IntervalBar {
                id: b.id,
                weight: b.weight,
                color: b.band.color(),
                tooltip: Tooltip {
                    header: Some(label.clone()),
                    rows: vec![TooltipRow::new(
                        tr(catalog, "analyze.interval.distribution.tooltipLabel"),
                        value,
                    )],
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

/// The longest session of the range, in minutes.
fn longest_session_item(zone: &LocalZone, peaks: Option<&PeakRecords>) -> SummaryItem {
    let session = peaks.and_then(|p| p.longest_session.as_ref());
    let mut item = SummaryItem::new(
        "analyze.peak.longestSession",
        or_dash(session.map(|s| js::number(js::round(s.duration_ms / 60000.0)))),
    )
    .description("analyze.peak.longestSessionDesc");
    item.context = session.map(|s| format_date_time_ms(zone, s.started_at_ms));
    item
}

pub fn interval_distribution_items(
    zone: &LocalZone,
    summary: &RhythmSummary,
    unit: IntervalUnit,
    peaks: Option<&PeakRecords>,
) -> Vec<SummaryItem> {
    let value = |v: Option<f64>| or_dash(v.map(|v| format_interval_value(v, unit)));
    vec![
        SummaryItem::new(
            "analyze.interval.distribution.summary.medianP50",
            value(summary.weighted_median_p50_ms),
        ),
        SummaryItem::new("analyze.interval.distribution.summary.fast", format_share(summary.fast_share))
            .description("analyze.interval.distribution.summary.fastDesc"),
        SummaryItem::new("analyze.interval.distribution.summary.normal", format_share(summary.normal_share))
            .description("analyze.interval.distribution.summary.normalDesc"),
        SummaryItem::new("analyze.interval.distribution.summary.slow", format_share(summary.slow_share))
            .description("analyze.interval.distribution.summary.slowDesc"),
        SummaryItem::new("analyze.interval.distribution.summary.pause", format_share(summary.pause_share))
            .description("analyze.interval.distribution.summary.pauseDesc"),
        SummaryItem::new(
            "analyze.interval.distribution.summary.longestPause",
            value(summary.longest_pause_ms),
        ),
        longest_session_item(zone, peaks),
    ]
}

pub fn interval_time_series_items(
    zone: &LocalZone,
    summary: &IntervalTimeSeriesSummary,
    unit: IntervalUnit,
    peaks: Option<&PeakRecords>,
) -> Vec<SummaryItem> {
    let value = |v: Option<f64>| or_dash(v.map(|v| format_interval_value(v, unit)));
    vec![
        SummaryItem::new(
            "analyze.interval.timeSeries.summary.medianP50",
            value(summary.weighted_median_p50_ms),
        ),
        SummaryItem::new("analyze.interval.timeSeries.summary.shortest", value(summary.shortest_interval_ms)),
        SummaryItem::new("analyze.interval.timeSeries.summary.longestPause", value(summary.longest_pause_ms)),
        longest_session_item(zone, peaks),
    ]
}
