// SPDX-License-Identifier: GPL-2.0-or-later
//! The WPM tab: the trend over time with the Backspace share, or the speed of
//! each hour of the day, and their stat cards.

use std::sync::Arc;

use pipette_analyze::SummaryItem;
use pipette_analyze::bucket::{bucket_minute_stats, bucket_width_ms};
use pipette_analyze::chart::{Axis, Tooltip};
use pipette_analyze::color::{Color, Token};
use pipette_analyze::error_proxy::build_bks_rate_buckets;
use pipette_analyze::filters::WpmViewMode;
use pipette_analyze::wpm::{
    HourBar, WpmPoint, bks_axis, build_hour_of_day_wpm, hour_of_day_bars, hour_of_day_items, wpm_axis,
    wpm_point_tooltip, wpm_reference_line, wpm_series, wpm_summary_from_buckets, wpm_time_series_items,
};
use pipette_stats::format::format_bucket_axis_label;
use pipette_stats::js;

use super::chart::{Category, ChartData, Ground, Reference, Series, SeriesKind, Side, YAxis};
use super::model::{Format, Input, time_axis};
use super::text::t;

/// The keys of the two series, as the legend names them.
pub const WPM: &str = "wpm";
pub const BKS_PERCENT: &str = "bksPercent";

pub struct WpmModel {
    /// `None` when the period holds no typing.
    pub chart: Option<Arc<ChartData>>,
    pub items: Vec<SummaryItem>,
}

pub fn build(input: &Input, format: &Format) -> WpmModel {
    match input.wpm.view_mode {
        WpmViewMode::TimeSeries => time_series(input, format),
        WpmViewMode::TimeOfDay => time_of_day(input, format),
    }
}

/// The benchmark line shows unless the settings switch it off.
fn shows_benchmark(input: &Input) -> bool {
    pipette_analyze::filters::pane_prefs(input.rows.stored().and_then(|s| s.analyze.as_ref())).show_benchmark
}

fn time_series(input: &Input, format: &Format) -> WpmModel {
    let Format { catalog, zone, locale, .. } = format;
    let (rows, range) = (input.rows.minutes(), input.range);
    let bucket = bucket_width_ms(range, input.wpm.granularity);
    let buckets = bucket_minute_stats(zone, rows, range, bucket);
    let bks = build_bks_rate_buckets(zone, input.rows.backspaces(), rows, range, bucket);
    let summary = wpm_summary_from_buckets(&buckets, input.wpm.min_active_ms);
    // The Backspace cards wait for their rows.
    let shares = input.rows.backspaces.is_some().then_some(&bks.summary);
    let items = wpm_time_series_items(zone, *locale, &summary, shares, input.rows.peak_records());
    let mut points = wpm_series(&buckets, &bks);
    // Without the rows there is no share to draw, not a share of zero.
    if input.rows.backspaces.is_none() {
        points.iter_mut().for_each(|p| p.bks_percent = None);
    }
    if points.is_empty() {
        return WpmModel { chart: None, items };
    }

    let shown = |key: &str| !input.hidden.contains(key);
    let benchmark = shows_benchmark(input);
    let empty_axis = || Axis::fixed(0., 1.);
    let left = wpm_axis(&points, shown(WPM), benchmark).unwrap_or_else(empty_axis);
    let right = bks_axis(&points).unwrap_or_else(empty_axis);
    let line = |key: &str, name: &str, color, side, kind, values: Vec<Option<f64>>, description| Series {
        key: key.to_owned().into(),
        name: t(catalog, name),
        description: Some(t(catalog, description)),
        color: Color::Token(color),
        side,
        kind,
        values,
        hidden: !shown(key),
    };
    let series = vec![
        line(
            WPM,
            "analyze.wpm.legend",
            Token::Accent,
            Side::Left,
            SeriesKind::Line { width: 2., dashed: false, dots: Some(3.), connect_gaps: false },
            points.iter().map(|p| Some(p.wpm)).collect(),
            "analyze.wpm.description",
        ),
        line(
            BKS_PERCENT,
            "analyze.wpm.errorProxy.legend",
            Token::Danger,
            Side::Right,
            SeriesKind::Line { width: 1.5, dashed: true, dots: None, connect_gaps: true },
            points.iter().map(|p| p.bks_percent).collect(),
            "analyze.wpm.errorProxy.description",
        ),
    ];
    let references = benchmark
        .then(|| wpm_reference_line(catalog))
        .map(|r| Reference { side: Side::Left, y: r.y, color: r.color, name: r.label.into(), dashed: true })
        .into_iter()
        .collect();
    let chart = ChartData {
        ground: Ground::default(),
        x: time_axis(zone, range, bucket),
        xs: points.iter().map(|p| p.bucket_start_ms).collect(),
        left: YAxis::new(left, js::number),
        right: Some(YAxis::new(right, |v| format!("{}%", js::number(v)))),
        series,
        references,
        legend: true,
        tooltip: point_tooltip(format, points, bucket, [shown(WPM), shown(BKS_PERCENT)]),
    };
    WpmModel { chart: Some(Arc::new(chart)), items }
}

/// The tooltip of a point, with the rows of the shown series.
fn point_tooltip(
    format: &Format,
    points: Vec<WpmPoint>,
    bucket: f64,
    shown: [bool; 2],
) -> super::chart::TooltipFor {
    let (catalog, zone) = (format.catalog.clone(), format.zone.clone());
    Arc::new(move |row| {
        let Some(point) = points.get(row) else { return Tooltip::default() };
        let header = format_bucket_axis_label(&zone, point.bucket_start_ms, bucket);
        let mut tooltip = wpm_point_tooltip(&catalog, header, point);
        let mut shown = shown.into_iter();
        tooltip.rows.retain(|_| shown.next().unwrap_or(true));
        // By name, as the shipped chart's tooltip lists them.
        tooltip.rows.sort_by(|a, b| a.label.cmp(&b.label));
        tooltip
    })
}

fn time_of_day(input: &Input, format: &Format) -> WpmModel {
    let Format { catalog, zone, locale, .. } = format;
    let hours = build_hour_of_day_wpm(zone, input.rows.minutes(), input.range, input.wpm.min_active_ms);
    let items = hour_of_day_items(*locale, &hours.summary);
    if hours.summary.total_keystrokes <= 0. {
        return WpmModel { chart: None, items };
    }
    let bars: Vec<HourBar> = hour_of_day_bars(catalog, *locale, &hours.bins);
    let top = Axis::from_zero(bars.iter().map(|b| b.wpm), true).unwrap_or_else(|| Axis::fixed(0., 1.));
    let categories = bars
        .into_iter()
        .map(|b| Category { name: b.label.into(), value: b.wpm, color: b.color, tooltip: b.tooltip })
        .collect();
    let chart = ChartData::categories(categories, YAxis::new(top, js::number), 2);
    WpmModel { chart: Some(Arc::new(chart)), items }
}
