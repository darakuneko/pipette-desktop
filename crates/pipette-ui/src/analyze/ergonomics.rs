// SPDX-License-Identifier: GPL-2.0-or-later
//! The Ergonomics tab: the keystrokes by hand, finger and row, or how the
//! scores moved over the weeks or months.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};
use indexmap::IndexMap;
use pipette_analyze::chart::Axis;
use pipette_analyze::color::{Color, Token};
use pipette_analyze::ergonomics::{
    CountBar, HeatmapByCell, PYRAMID_LEFT_COLOR, PYRAMID_RIGHT_COLOR, Pyramid, aggregate_ergonomics,
    ergonomics_by_pos, ergonomics_charts, merge_layer_heatmaps, pyramid_tick_label,
};
use pipette_analyze::filters::{ErgonomicsViewMode, pane_prefs};
use pipette_analyze::learning_curve::{
    LearningCurveBucket, TrendCard, build_learning_curve, learning_axes, learning_axis_label, learning_cards,
    learning_tooltip,
};
use pipette_layout::KleKey;

use super::chart::{Category, ChartData, HBar, HBarData, Series, SeriesKind, Side, XAxis, YAxis, hbar};
use super::model::{Format, Input};
use super::pane::{PaneView, message};
use super::ports::Data;
use crate::components::RemStyled as _;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_BASE, LINE_SM, LINE_XS, RADIUS, TEXT_BASE, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// The heights of the hand and finger charts, and of the row charts.
const HAND_HEIGHT: f32 = 280.;
const ROW_HEIGHT: f32 = 240.;
/// The room of the category names of the two pyramids.
const FINGER_NAMES: f32 = 72.;
const ROW_NAMES: f32 = 80.;
const CURVE_HEIGHT: f32 = 320.;

pub enum ErgonomicsModel {
    NoSnapshot,
    NoLayout,
    /// No keystroke in the period.
    Empty,
    Snapshot(Box<SnapshotCharts>),
    LearningEmpty,
    Learning {
        chart: Arc<ChartData>,
        cards: Vec<TrendCard>,
    },
}

pub struct SnapshotCharts {
    pub hand: Arc<ChartData>,
    pub finger: Arc<HBarData>,
    pub row: Arc<ChartData>,
    pub row_load: Arc<HBarData>,
}

fn counts(bars: Vec<CountBar>) -> Arc<ChartData> {
    let axis = Axis::from_zero(bars.iter().map(|b| b.value), true).unwrap_or_else(|| Axis::fixed(0., 1.));
    let y = YAxis::new(axis, pipette_stats::js::number);
    let categories = bars
        .into_iter()
        .map(|b| Category {
            name: b.label.into(),
            value: b.value,
            color: Color::Token(Token::Accent),
            tooltip: b.tooltip,
        })
        .collect();
    Arc::new(ChartData::categories(categories, y, 1))
}

/// Left against right, the left growing to the left of zero.
fn pyramid(format: &Format, pyramid: Pyramid, names_width: f32) -> Arc<HBarData> {
    let ticks = pyramid.axis.ticks.iter().map(|&v| pyramid_tick_label(format.locale, v).into()).collect();
    let names = pyramid.bars.iter().map(|b| SharedString::from(b.category.clone())).collect();
    let bars = pyramid
        .bars
        .iter()
        .map(|b| {
            vec![
                HBar { from: 0., to: b.left, color: PYRAMID_LEFT_COLOR },
                HBar { from: 0., to: b.right, color: PYRAMID_RIGHT_COLOR },
            ]
        })
        .collect();
    Arc::new(HBarData {
        names,
        bars,
        axis: pyramid.axis,
        ticks,
        tooltips: pyramid.bars.into_iter().map(|b| b.tooltip).collect(),
        names_width,
        font: 11.,
        ends: Vec::new(),
        row_lines: false,
    })
}

fn curve(input: &Input, format: &Format, buckets: Vec<LearningCurveBucket>) -> ErgonomicsModel {
    let Format { catalog, locale, zone, .. } = format;
    let Some((x, y)) = learning_axes(&buckets) else { return ErgonomicsModel::LearningEmpty };
    let ticks = x
        .ticks
        .iter()
        .map(|&at| (at, learning_axis_label(zone, at, input.ergonomics.period).into()))
        .collect();
    let line = |key: &str, color, main: bool, score: fn(&LearningCurveBucket) -> f64| Series {
        key: key.to_owned().into(),
        name: catalog
            .t(&format!("analyze.ergonomics.learning.score.{key}"), &pipette_i18n::Args::new())
            .into(),
        description: None,
        color: Color::Token(color),
        side: Side::Left,
        kind: SeriesKind::Line {
            width: if main { 2. } else { 1. },
            dashed: !main,
            dots: main.then_some(3.),
            connect_gaps: false,
        },
        values: buckets.iter().map(|b| Some(score(b))).collect(),
        hidden: false,
    };
    let series = vec![
        line("overall", Token::Accent, true, |b| b.overall),
        line("fingerLoad", Token::AccentHover, false, |b| b.finger_load_deviation),
        line("handBalance", Token::Success, false, |b| b.hand_balance),
        line("homeRowStay", Token::Warning, false, |b| b.home_row_stay),
    ];
    let cards = learning_cards(catalog, &buckets);
    let tooltips: Vec<_> = buckets.iter().map(|b| learning_tooltip(catalog, *locale, zone, b)).collect();
    let chart = Arc::new(ChartData {
        ground: Default::default(),
        x: XAxis::Values { axis: x, ticks },
        xs: buckets.iter().map(|b| b.bucket_start_ms).collect(),
        left: YAxis::new(y, pipette_analyze::learning_curve::format_score),
        right: None,
        series,
        references: Vec::new(),
        legend: false,
        tooltip: Arc::new(move |row| tooltips.get(row).cloned().unwrap_or_default()),
    });
    ErgonomicsModel::Learning { chart, cards }
}

pub fn build(input: &Input, format: &Format) -> ErgonomicsModel {
    let Some(keymap) = input.keymap() else { return ErgonomicsModel::NoSnapshot };
    let keys: &[KleKey] = keymap.layout.as_ref().map_or(&[], |l| &l.keys);
    if keys.is_empty() {
        return ErgonomicsModel::NoLayout;
    }
    if input.ergonomics.view_mode == ErgonomicsViewMode::Learning {
        let buckets = build_learning_curve(
            &format.zone,
            input.rows.matrix_days(),
            input.range,
            input.ergonomics.period,
            &ergonomics_by_pos(keys),
            input.ergonomics.min_sample_keystrokes,
        );
        return curve(input, format, buckets);
    }
    let layers: IndexMap<u32, HeatmapByCell> = input
        .rows
        .layers
        .iter()
        .filter_map(|(layer, data)| match data.as_ref() {
            Data::LayerHeat(cells) => Some((*layer, cells.clone())),
            _ => None,
        })
        .collect();
    let assigned = pane_prefs(input.analyze()).finger_assignments;
    let aggregation = aggregate_ergonomics(&merge_layer_heatmaps(&layers), keys, Some(&assigned));
    if aggregation.total == 0.0 {
        return ErgonomicsModel::Empty;
    }
    let charts = ergonomics_charts(&format.catalog, format.locale, &aggregation);
    ErgonomicsModel::Snapshot(Box::new(SnapshotCharts {
        hand: counts(charts.hand),
        finger: pyramid(format, charts.finger_pyramid, FINGER_NAMES),
        row: counts(charts.row),
        row_load: pyramid(format, charts.row_pyramid, ROW_NAMES),
    }))
}

/// A chart under its heading.
fn section(title: SharedString, cx: &Context<PaneView>) -> gpui_kit::Div {
    let title = div()
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.palette().content_secondary)
        .child(title);
    div().flex().flex_col().gap(space(1.)).min_w_0().child(title)
}

impl PaneView {
    pub(super) fn ergonomics(&self, model: &ErgonomicsModel, cx: &mut Context<Self>) -> AnyElement {
        let note = |id, key: &str, cx: &Context<Self>| message(id, cx.t(key), cx);
        match model {
            ErgonomicsModel::NoSnapshot => {
                note("analyze-ergonomics-no-snapshot", "analyze.ergonomics.noSnapshot", cx)
            }
            ErgonomicsModel::NoLayout => {
                note("analyze-ergonomics-no-layout", "analyze.ergonomics.noLayout", cx)
            }
            ErgonomicsModel::Empty => note("analyze-ergonomics-empty", "analyze.ergonomics.noData", cx),
            ErgonomicsModel::LearningEmpty => {
                note("analyze-ergonomics-learning-empty", "analyze.ergonomics.learning.noData", cx)
            }
            ErgonomicsModel::Snapshot(charts) => self.ergonomics_snapshot(charts, cx),
            ErgonomicsModel::Learning { chart, cards } => self.learning(chart, cards, cx),
        }
    }

    fn ergonomics_snapshot(&self, charts: &SnapshotCharts, cx: &mut Context<Self>) -> AnyElement {
        let title = |key: &str, cx: &Context<Self>| cx.t(&format!("analyze.ergonomics.{key}"));
        let pair = |left: gpui_kit::Div, right: gpui_kit::Div| {
            div()
                .grid()
                .grid_cols(4)
                .gap(space(4.))
                .flex_shrink_0()
                .child(left.col_span(1))
                .child(right.col_span(3))
        };
        let hand = self.chart("analyze-ergonomics-hand", &charts.hand, cx);
        let hand = section(title("handBalance", cx), cx).child(hand.h(rem(HAND_HEIGHT)));
        let finger = hbar("analyze-ergonomics-finger".into(), &charts.finger, HAND_HEIGHT, &self.tip);
        let finger = section(title("fingerLoad", cx), cx).child(finger);
        let row = self.chart("analyze-ergonomics-row", &charts.row, cx);
        let row = section(title("rowUsage", cx), cx).child(row.h(rem(ROW_HEIGHT)));
        let load = hbar("analyze-ergonomics-row-pyramid".into(), &charts.row_load, ROW_HEIGHT, &self.tip);
        let load = section(title("rowLoad", cx), cx).child(load);
        div()
            .id("analyze-ergonomics")
            .test_support()
            .flex()
            .flex_col()
            .gap(space(4.))
            .child(pair(hand, finger))
            .child(pair(row, load))
            .into_any_element()
    }

    fn learning(&self, chart: &Arc<ChartData>, cards: &[TrendCard], cx: &mut Context<Self>) -> AnyElement {
        let drawn = self.chart("analyze-ergonomics-learning-chart", chart, cx);
        let palette = cx.palette();
        let card = |card: &TrendCard| {
            div()
                .flex()
                .flex_col()
                .rounded(RADIUS)
                .border_rem(1.)
                .border_color(palette.edge)
                .bg(palette.surface)
                .px(space(3.))
                .py(space(2.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .child(div().text_color(palette.content_muted).child(SharedString::from(card.label.clone())))
                .child(
                    div()
                        .text_size(TEXT_BASE)
                        .line_height(LINE_BASE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.content)
                        .child(SharedString::from(card.value.clone())),
                )
                .children(card.delta.clone().map(|delta| {
                    div().text_color(palette.content_secondary).child(SharedString::from(delta))
                }))
        };
        let read_out: Vec<String> = cards.iter().map(|c| format!("{}: {}", c.label, c.value)).collect();
        div()
            .id("analyze-ergonomics-learning")
            .test_support()
            .flex()
            .flex_col()
            .gap(space(3.))
            .child(drawn.h(rem(CURVE_HEIGHT)).flex_shrink_0())
            .child(
                div()
                    .grid()
                    .grid_cols(4)
                    .gap(space(2.))
                    .flex_shrink_0()
                    .children(cards.iter().map(card))
                    .id("analyze-ergonomics-learning-cards")
                    .role(gpui_kit::Role::Group)
                    .aria_label(SharedString::from(read_out.join(", ")))
                    .test_support(),
            )
            .child(
                div()
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(palette.content_muted)
                    .child(cx.t("analyze.ergonomics.learning.relativeTrendNote")),
            )
            .into_any_element()
    }
}
