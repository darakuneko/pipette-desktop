// SPDX-License-Identifier: GPL-2.0-or-later
//! The Interval tab: the quartiles over time with the rollover rate, or one of
//! the distributions: intervals, keypress durations and the tapping term
//! advisor.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Styled as _,
    TestSupportExt as _, div, prelude::*,
};
use pipette_analyze::SummaryItem;
use pipette_analyze::bucket::{bucket_minute_stats, bucket_width_ms};
use pipette_analyze::chart::{Axis, Tooltip};
use pipette_analyze::color::{Color, Token};
use pipette_analyze::duration::{duration_bars, duration_items, sum_duration_totals};
use pipette_analyze::filters::{DistributionSection, IntervalUnit, IntervalViewMode};
use pipette_analyze::interval::{
    IntervalPoint, Quartile, build_interval_histogram, build_interval_time_series_summary, interval_axis,
    interval_axis_title, interval_bars, interval_distribution_items, interval_point_tooltip,
    interval_reference_line, interval_series, interval_tick_label, interval_time_series_items,
};
use pipette_analyze::rollover::{
    RolloverPoint, bucket_rollover_minutes, effective_sampling_period, overall_rollover_ratio, rollover_axis,
    rollover_items, rollover_point_tooltip, rollover_reference_line, rollover_series,
};
use pipette_analyze::tapping_term::{
    TappingTermCard, analyze_tapping_term, select_tap_hold_duration_cells, select_tap_hold_matrix_cells,
    tap_hold_position_keys, tapping_term_card,
};
use pipette_stats::format::format_bucket_axis_label;
use pipette_stats::{js, locale};

use super::chart::{Category, ChartData, Ground, Reference, Series, SeriesKind, Side, TooltipFor, YAxis};
use super::model::{Format, Input, time_axis};
use super::pane::{PaneView, message};
use super::stat;
use super::text::t;
use crate::components::RemStyled as _;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, TEXT_2XS, TEXT_SM, rem, space};
use crate::theme::ActivePalette as _;

/// The height of the charts that do not fill the view.
const CHART_HEIGHT: f32 = 256.;
/// The least height of the interval trend, which the view scrolls below.
const TREND_MIN_HEIGHT: f32 = 120.;

pub struct Rollover {
    /// `None` without a minute of observed pairs.
    pub chart: Option<Arc<ChartData>>,
    pub items: Vec<SummaryItem>,
    /// Whether the note on the reference line shows.
    pub note: bool,
}

pub enum IntervalModel {
    Trend {
        chart: Option<Arc<ChartData>>,
        items: Vec<SummaryItem>,
        rollover: Option<Rollover>,
    },
    Histogram {
        chart: Option<Arc<ChartData>>,
        items: Vec<SummaryItem>,
    },
    Duration {
        chart: Option<Arc<ChartData>>,
        items: Vec<SummaryItem>,
    },
    /// `None` while the keyboard is not connected.
    TappingTerm(Option<TappingTermCard>),
}

pub fn build(input: &Input, format: &Format) -> IntervalModel {
    if input.interval.view_mode == IntervalViewMode::TimeSeries {
        return trend(input, format);
    }
    match input.section {
        DistributionSection::Interval => histogram(input, format),
        DistributionSection::Duration => durations(input, format),
        DistributionSection::TappingTerm => tapping_term(input, format),
    }
}

/// The line of one quartile.
fn quartile_series(input: &Input, format: &Format, quartile: Quartile, points: &[IntervalPoint]) -> Series {
    let key = quartile.as_str();
    let median = quartile == Quartile::P50;
    Series {
        key: key.into(),
        name: t(&format.catalog, &format!("analyze.interval.legend.{key}")),
        description: Some(t(&format.catalog, &format!("analyze.interval.description.{key}"))),
        color: quartile.color(),
        side: Side::Left,
        kind: SeriesKind::Line {
            width: if median { 2. } else { 1.5 },
            dashed: false,
            dots: median.then_some(2.),
            connect_gaps: true,
        },
        values: points.iter().map(|p| p.value(quartile)).collect(),
        hidden: input.hidden.contains(key),
    }
}

fn trend(input: &Input, format: &Format) -> IntervalModel {
    let Format { catalog, zone, .. } = format;
    let (rows, range) = (input.rows.minutes(), input.range);
    let unit = input.interval.unit;
    let benchmark = pipette_analyze::filters::pane_prefs(input.analyze()).show_benchmark;
    let bucket = bucket_width_ms(range, input.wpm.granularity);
    let points = interval_series(&bucket_minute_stats(zone, rows, range, bucket));
    let summary = build_interval_time_series_summary(rows, range);
    let items = interval_time_series_items(zone, &summary, unit, input.rows.peak_records());

    let shown: Vec<Quartile> =
        Quartile::ALL.into_iter().filter(|q| !input.hidden.contains(q.as_str())).collect();
    let axis = interval_axis(&points, &shown, benchmark).unwrap_or_else(|| Axis::fixed(1., 1000.));
    let chart = (!points.is_empty()).then(|| {
        let series = Quartile::ALL.into_iter().map(|q| quartile_series(input, format, q, &points)).collect();
        let mut left = YAxis::new(axis, |v| interval_tick_label(v, unit));
        left.title = Some(interval_axis_title(unit).into());
        let references = benchmark
            .then(|| interval_reference_line(catalog))
            .map(|r| Reference {
                side: Side::Left,
                y: r.y,
                color: r.color,
                name: r.label.into(),
                dashed: true,
            })
            .into_iter()
            .collect();
        Arc::new(ChartData {
            ground: Ground::default(),
            x: time_axis(zone, range, bucket),
            xs: points.iter().map(|p| p.bucket_start_ms).collect(),
            left,
            right: None,
            series,
            references,
            legend: true,
            tooltip: trend_tooltip(format, points, shown, unit, bucket),
        })
    });
    let rollover = input.rows.rollover.is_some().then(|| rollover(input, format, bucket, benchmark));
    IntervalModel::Trend { chart, items, rollover }
}

fn trend_tooltip(
    format: &Format,
    points: Vec<IntervalPoint>,
    shown: Vec<Quartile>,
    unit: IntervalUnit,
    bucket: f64,
) -> TooltipFor {
    let (catalog, zone) = (format.catalog.clone(), format.zone.clone());
    Arc::new(move |row| {
        let Some(point) = points.get(row) else { return Tooltip::default() };
        let header = format_bucket_axis_label(&zone, point.bucket_start_ms, bucket);
        interval_point_tooltip(&catalog, header, point, &shown, unit)
    })
}

fn rollover(input: &Input, format: &Format, bucket: f64, benchmark: bool) -> Rollover {
    let Format { catalog, zone, .. } = format;
    let (rows, range) = (input.rows.rollover(), input.range);
    let period = effective_sampling_period(input.rows.minutes());
    let items = rollover_items(overall_rollover_ratio(rows), &period);
    let chart = (!rows.is_empty()).then(|| {
        let points = rollover_series(&bucket_rollover_minutes(zone, rows, range, bucket));
        let series = Series {
            key: "rollover".into(),
            name: t(catalog, "analyze.rollover.chart.legend"),
            description: None,
            color: Color::Token(Token::Accent),
            side: Side::Left,
            kind: SeriesKind::Line { width: 2., dashed: false, dots: None, connect_gaps: false },
            values: points.iter().map(|p| p.ratio_percent).collect(),
            hidden: false,
        };
        let references = benchmark
            .then(|| rollover_reference_line(catalog))
            .map(|r| Reference {
                side: Side::Left,
                y: r.y,
                color: r.color,
                name: r.label.into(),
                dashed: true,
            })
            .into_iter()
            .collect();
        Arc::new(ChartData {
            ground: Ground::default(),
            x: time_axis(zone, range, bucket),
            xs: points.iter().map(|p| p.bucket_start_ms).collect(),
            left: YAxis::new(rollover_axis(benchmark), |v| format!("{}%", js::number(v))),
            right: None,
            series: vec![series],
            references,
            legend: false,
            tooltip: rollover_tooltip(format, points, bucket),
        })
    });
    Rollover { chart, items, note: benchmark }
}

fn rollover_tooltip(format: &Format, points: Vec<RolloverPoint>, bucket: f64) -> TooltipFor {
    let (catalog, zone) = (format.catalog.clone(), format.zone.clone());
    Arc::new(move |row| {
        let Some(point) = points.get(row) else { return Tooltip::default() };
        let header = format_bucket_axis_label(&zone, point.bucket_start_ms, bucket);
        rollover_point_tooltip(&catalog, header, point)
    })
}

/// A bar chart of named categories from zero.
fn category_chart(categories: Vec<Category>, format: &Format) -> Arc<ChartData> {
    let axis =
        Axis::from_zero(categories.iter().map(|c| c.value), true).unwrap_or_else(|| Axis::fixed(0., 1.));
    let locale = format.locale;
    let left = YAxis::new(axis, |v| locale::rounded(locale, v));
    Arc::new(ChartData::categories(categories, left, 1))
}

fn histogram(input: &Input, format: &Format) -> IntervalModel {
    let histogram = build_interval_histogram(input.rows.minutes(), input.range);
    let items = interval_distribution_items(
        &format.zone,
        &histogram.summary,
        input.interval.unit,
        input.rows.peak_records(),
    );
    let chart = (histogram.total_weight > 0.).then(|| {
        let bars = interval_bars(&format.catalog, format.locale, &histogram);
        let categories = bars
            .into_iter()
            .map(|b| Category { name: b.label.into(), value: b.weight, color: b.color, tooltip: b.tooltip })
            .collect();
        category_chart(categories, format)
    });
    IntervalModel::Histogram { chart, items }
}

fn durations(input: &Input, format: &Format) -> IntervalModel {
    let totals = sum_duration_totals(input.rows.durations());
    let items = duration_items(&format.catalog, format.locale, &totals);
    let chart = (totals.samples > 0.).then(|| {
        let bars = duration_bars(&format.catalog, format.locale, input.theme, &totals);
        let categories = bars
            .into_iter()
            .map(|b| Category {
                name: b.label.into(),
                value: b.count,
                color: Color::Hsl(b.color),
                tooltip: b.tooltip,
            })
            .collect();
        category_chart(categories, format)
    });
    IntervalModel::Duration { chart, items }
}

fn tapping_term(input: &Input, format: &Format) -> IntervalModel {
    let (Some(term), Some(keymap)) = (input.connected_term, input.keymap()) else {
        return IntervalModel::TappingTerm(None);
    };
    let keys = tap_hold_position_keys(&format.table, keymap);
    let totals = sum_duration_totals(select_tap_hold_duration_cells(&keys, input.rows.durations()));
    let (taps, holds) = select_tap_hold_matrix_cells(&keys, input.rows.matrix())
        .into_iter()
        .fold((0., 0.), |(taps, holds), cell| (taps + cell.tap, holds + cell.hold));
    let advice = analyze_tapping_term(&totals.hist, term.term_ms);
    let card = tapping_term_card(&format.catalog, format.locale, term, &advice, &totals, taps, holds);
    IntervalModel::TappingTerm(Some(card))
}

/// A part of the view under a line.
fn divided(cx: &Context<PaneView>) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(space(2.))
        .pt(space(3.))
        .border_top_rem(1.)
        .border_color(cx.palette().edge)
}

fn title(text: SharedString, cx: &Context<PaneView>) -> gpui_kit::Div {
    div()
        .flex_shrink_0()
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(cx.palette().content)
        .child(text)
}

fn note(id: &'static str, text: SharedString, cx: &Context<PaneView>) -> impl IntoElement + use<> {
    div()
        .id(id)
        .test_support()
        .aria_label(text.clone())
        .text_size(TEXT_2XS)
        .text_color(cx.palette().content_muted)
        .child(text)
}

impl PaneView {
    fn interval_trend(
        &self,
        chart: Option<&Arc<ChartData>>,
        items: &[SummaryItem],
        rollover: Option<&Rollover>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let trend = match chart {
            None => message("analyze-interval-empty", cx.t("analyze.noData"), cx),
            Some(data) => div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(space(2.))
                .child(title(cx.t("analyze.interval.timeSeries.sectionTitle"), cx))
                .child(
                    // Placed, so that the chart has a height to fill.
                    div().relative().flex_1().min_h(rem(TREND_MIN_HEIGHT)).child(
                        div().absolute().top_0().left_0().right_0().bottom_0().child(self.chart(
                            "analyze-interval-chart",
                            data,
                            cx,
                        )),
                    ),
                )
                .child(stat::grid("analyze-interval-timeseries-summary", items, None, cx))
                .into_any_element(),
        };
        let rollover = match rollover {
            None => message("analyze-rollover-loading", cx.t("common.loading"), cx),
            Some(rollover) => {
                let section = divided(cx).child(title(cx.t("analyze.rollover.sectionTitle"), cx));
                let section = match &rollover.chart {
                    None => section.child(message("analyze-rollover-empty", cx.t("analyze.noData"), cx)),
                    Some(data) => section
                        .child(div().h(rem(CHART_HEIGHT)).child(self.chart(
                            "analyze-rollover-chart",
                            data,
                            cx,
                        )))
                        .children(rollover.note.then(|| {
                            note(
                                "analyze-rollover-under-bias-note",
                                cx.t("analyze.rollover.underBiasNote"),
                                cx,
                            )
                        })),
                };
                section
                    .child(stat::grid("analyze-rollover-summary", &rollover.items, None, cx))
                    .into_any_element()
            }
        };
        div().flex().flex_col().h_full().gap(space(3.)).child(trend).child(rollover).into_any_element()
    }

    /// A distribution's chart over its cards, or `empty` without one.
    fn distribution(
        &self,
        id: &'static str,
        chart: Option<&Arc<ChartData>>,
        items: &[SummaryItem],
        empty: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(data) = chart else {
            return message("analyze-interval-empty", cx.t(empty), cx);
        };
        div()
            .flex()
            .flex_col()
            .gap(space(2.))
            .child(div().h(rem(CHART_HEIGHT)).flex_shrink_0().child(self.chart(id, data, cx)))
            .child(stat::grid("analyze-interval-distribution-summary", items, None, cx))
            .into_any_element()
    }

    fn tapping_term(&self, card: Option<&TappingTermCard>, cx: &mut Context<Self>) -> AnyElement {
        let section = divided(cx);
        let Some(card) = card else {
            let guidance = message("analyze-tapping-term-guidance", cx.t("analyze.tappingTerm.guidance"), cx);
            return section.child(guidance).into_any_element();
        };
        section
            .child(stat::grid("analyze-tapping-term-summary", &card.items, None, cx))
            .child(note("analyze-tapping-term-verdict", card.verdict.clone().into(), cx))
            .child(note("analyze-tapping-term-note", card.note.clone().into(), cx))
            .into_any_element()
    }

    pub(super) fn interval(&self, model: &IntervalModel, cx: &mut Context<Self>) -> AnyElement {
        match model {
            IntervalModel::Trend { chart, items, rollover } => {
                self.interval_trend(chart.as_ref(), items, rollover.as_ref(), cx)
            }
            IntervalModel::Histogram { chart, items } => self.distribution(
                "analyze-interval-distribution-chart",
                chart.as_ref(),
                items,
                "analyze.noData",
                cx,
            ),
            IntervalModel::Duration { chart, items } => self.distribution(
                "analyze-duration-chart",
                chart.as_ref(),
                items,
                "analyze.duration.empty",
                cx,
            ),
            IntervalModel::TappingTerm(card) => self.tapping_term(card.as_ref(), cx),
        }
    }
}
