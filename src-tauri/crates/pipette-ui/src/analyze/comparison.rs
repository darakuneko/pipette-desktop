// SPDX-License-Identifier: GPL-2.0-or-later
//! The Layout Comparison tab: the recorded typing placed on another key
//! label layout, against the one it was typed with.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div,
};
use pipette_analyze::chart::Axis;
use pipette_analyze::color::{Color, Token};
use pipette_analyze::layout_comparison::{
    BUILTIN_QWERTY_LAYOUT_ID, BUILTIN_QWERTY_LAYOUT_NAME, MetricSection, TargetResult, column_labels,
    diff_tick_label, finger_diff_bars, heatmap_diff_colors, heatmap_diff_legend, max_skip_rate, metric_table,
    skip_warning,
};
use pipette_analyze::snapshot::SnapshotLayout;
use pipette_layout::{LayoutOptionValues, MatrixPos, visible_keys};

use super::chart::{Category, ChartData, Reference, Side, YAxis, resolve};
use super::model::{Format, Input};
use super::pane::{PaneView, message};
use crate::components::RemStyled as _;
use crate::i18n::{Args, Translate as _};
use crate::keyboard::{Fill, KeyMarks, KeyboardOptions, KeyboardProps, KeyboardView, Slot, keyboard};
use crate::metrics::{LINE_SM, LINE_XS, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// The height of the finger chart.
const FINGER_HEIGHT: f32 = 260.;

pub struct Shown {
    /// The name of the compared layout.
    pub target: SharedString,
    /// The keys with more or fewer presses; `None` without a keymap layout.
    pub board: Option<KeyboardProps>,
    pub finger: Arc<ChartData>,
    /// The column names of the metric table.
    pub columns: Vec<SharedString>,
    pub table: Vec<MetricSection>,
    /// Said when many presses could not be placed; empty without that.
    pub warning: SharedString,
}

pub enum ComparisonModel {
    NoSnapshot,
    NoTarget,
    NoData,
    Shown(Box<Shown>),
}

impl ComparisonModel {
    pub fn board(&self) -> Option<KeyboardProps> {
        match self {
            Self::Shown(shown) => shown.board.clone(),
            _ => None,
        }
    }
}

fn board(input: &Input, current: &TargetResult, target: &TargetResult) -> Option<KeyboardProps> {
    let layout: &SnapshotLayout = input.keymap()?.layout.as_ref().filter(|l| !l.keys.is_empty())?;
    let fills: HashMap<Slot, Fill> = heatmap_diff_colors(current, target, layout)
        .into_iter()
        .filter_map(|(pos, color)| {
            let (row, col) = pos.split_once(',')?;
            let pos = MatrixPos::new(row.parse().ok()?, col.parse().ok()?);
            Some((Slot::Key(pos), Fill::Color(rgba(color))))
        })
        .collect();
    Some(KeyboardProps {
        keys: visible_keys(&layout.keys, &LayoutOptionValues::default()).into(),
        marks: KeyMarks { fills: Arc::new(fills), ..KeyMarks::default() },
        options: KeyboardOptions { read_only: true, ..KeyboardOptions::default() },
        ..KeyboardProps::default()
    })
}

fn rgba(c: pipette_analyze::color::Rgba) -> gpui_kit::Rgba {
    gpui_kit::Rgba {
        r: f32::from(c.r) / 255.,
        g: f32::from(c.g) / 255.,
        b: f32::from(c.b) / 255.,
        a: c.a as f32,
    }
}

pub fn build(input: &Input, format: &Format) -> ComparisonModel {
    let Format { catalog, .. } = format;
    if input.keymap().is_none() {
        return ComparisonModel::NoSnapshot;
    }
    if input.layout_comparison.target_layout_id.is_none() {
        return ComparisonModel::NoTarget;
    }
    let targets = input.rows.comparison();
    let [current, target] = targets else { return ComparisonModel::NoData };
    let name_of = |id: &str| {
        let stored = input.rows.key_labels().iter().find(|(stored, _)| stored == id);
        stored
            .map(|(_, name)| name.clone())
            .or_else(|| (id == BUILTIN_QWERTY_LAYOUT_ID).then(|| BUILTIN_QWERTY_LAYOUT_NAME.to_owned()))
    };
    let columns = column_labels(catalog, targets, name_of);
    let bars = finger_diff_bars(catalog, current, target);
    let axis = Axis::from_zero(bars.iter().map(|b| b.diff), true).unwrap_or_else(|| Axis::fixed(0., 1.));
    let y = YAxis::new(axis, diff_tick_label);
    let categories = bars
        .into_iter()
        .map(|b| Category { name: b.label.into(), value: b.diff, color: b.color, tooltip: b.tooltip })
        .collect();
    let mut finger = ChartData::categories(categories, y, 1);
    finger.references.push(Reference {
        side: Side::Left,
        y: 0.,
        color: Color::Token(Token::ContentMuted),
        name: SharedString::default(),
        dashed: false,
    });
    ComparisonModel::Shown(Box::new(Shown {
        target: columns.get(1).cloned().unwrap_or_default().into(),
        board: board(input, current, target),
        finger: Arc::new(finger),
        columns: columns.into_iter().map(SharedString::from).collect(),
        table: metric_table(catalog, targets),
        warning: skip_warning(catalog, Some(max_skip_rate(targets)), None, false).into(),
    }))
}

/// The keyboard of the key differences.
pub struct ComparisonView {
    board: Option<Entity<KeyboardView>>,
}

impl ComparisonView {
    pub fn new() -> Self {
        Self { board: None }
    }

    pub fn show(&mut self, props: Option<KeyboardProps>, window: &mut Window, cx: &mut Context<Self>) {
        match (props, &self.board) {
            (Some(props), Some(board)) => {
                board.update(cx, |board, cx| board.set_props(props, window, cx));
            }
            (Some(props), None) => {
                self.board =
                    Some(cx.new(|cx| KeyboardView::new("analyze-comparison-board", props, window, cx)));
            }
            (None, _) => self.board = None,
        }
        cx.notify();
    }
}

impl Render for ComparisonView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let board = self.board.as_ref().map(|board| keyboard(board, window, cx));
        div().flex().justify_center().children(board)
    }
}

fn heading(text: SharedString, cx: &Context<PaneView>) -> gpui_kit::Div {
    div()
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.palette().content_secondary)
        .child(text)
}

impl PaneView {
    fn metric_table(&self, shown: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let row = |cells: Vec<SharedString>| {
            div().flex().w_full().py(space(1.)).children(cells.into_iter().enumerate().map(|(i, cell)| {
                // The metric names take a column of their own width.
                let column = div().min_w_0().pr(space(3.)).truncate().child(cell);
                if i == 0 { column.w(rem(160.)).flex_shrink_0() } else { column.flex_1() }
            }))
        };
        let metric = cx.t("analyze.layoutComparison.headers.metric");
        let head = std::iter::once(metric).chain(shown.columns.iter().cloned()).collect();
        let head = row(head).border_bottom_rem(1.).border_color(palette.edge).font_weight(FontWeight::MEDIUM);
        let mut index = 0_usize;
        let mut sections = Vec::new();
        for section in &shown.table {
            let title = SharedString::from(section.title.to_uppercase());
            sections.push(
                div()
                    .py(space(1.))
                    .bg(palette.surface_alt)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.content_secondary)
                    .child(title)
                    .into_any_element(),
            );
            for (label, cells) in &section.rows {
                let read_out = format!("{label}: {}", cells.join(", "));
                let cells = std::iter::once(label).chain(cells).map(|c| SharedString::from(c.clone()));
                sections.push(
                    row(cells.collect())
                        .border_bottom_rem(1.)
                        .border_color(palette.edge)
                        .id(("analyze-layout-comparison-row", index))
                        .role(Role::Row)
                        .aria_label(read_out)
                        .test_support()
                        .into_any_element(),
                );
                index += 1;
            }
        }
        div()
            .id("analyze-layout-comparison-metric-table")
            .test_support()
            .flex()
            .flex_col()
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content)
            .child(head)
            .children(sections)
            .into_any_element()
    }

    fn shown_comparison(&self, shown: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let target = Args::new().with("target", shown.target.to_string());
        let palette = cx.palette();
        let (decrease, increase) = heatmap_diff_legend();
        let swatch = |color, key: &str, cx: &Context<Self>| {
            let square = div()
                .size(rem(12.))
                .rounded(rem(2.))
                .border_rem(1.)
                .border_color(palette.edge)
                .bg(resolve(Color::Rgba(color), cx));
            let label = cx.t(&format!("analyze.layoutComparison.heatmapDiffLegend.{key}"));
            div().flex().items_center().gap(space(1.)).child(square).child(label)
        };
        let legend = div()
            .flex()
            .gap(space(3.))
            .text_size(TEXT_XS)
            .text_color(palette.content_muted)
            .child(swatch(decrease, "decrease", cx))
            .child(swatch(increase, "increase", cx));
        let title = cx.t_args("analyze.layoutComparison.heatmapDiffTitle", &target);
        let keys = div()
            .id("analyze-layout-comparison-heatmap-diff")
            .test_support()
            .flex()
            .flex_col()
            .gap(space(1.))
            .flex_shrink_0()
            .child(heading(title, cx))
            .child(legend)
            .child(self.comparison_board.clone());
        let title = cx.t_args("analyze.layoutComparison.fingerDiffTitle", &target);
        let chart = self.chart("analyze-layout-comparison-finger-chart", &shown.finger, cx);
        let fingers = div()
            .id("analyze-layout-comparison-finger-diff")
            .test_support()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(space(1.))
            .child(heading(title, cx))
            .child(chart.h(rem(FINGER_HEIGHT)));
        let warning = (!shown.warning.is_empty())
            .then(|| message("analyze-layout-comparison-skip-warning", shown.warning.clone(), cx));
        let left = div()
            .id("analyze-layout-comparison-charts")
            .test_support()
            .flex()
            .flex_col()
            .col_span(3)
            .gap(space(4.))
            .h_full()
            .min_w_0()
            .overflow_y_scroll()
            .child(keys)
            .child(fingers)
            .children(warning);
        let right = div()
            .id("analyze-layout-comparison-metrics")
            .test_support()
            .col_span(2)
            .h_full()
            .min_w_0()
            .overflow_y_scroll()
            .child(self.metric_table(shown, cx));
        div().grid().grid_cols(5).gap(space(4.)).h_full().child(left).child(right).into_any_element()
    }

    pub(super) fn comparison(&self, model: &ComparisonModel, cx: &mut Context<Self>) -> AnyElement {
        let note = |id, key: &str, cx: &Context<Self>| message(id, cx.t(key), cx);
        match model {
            ComparisonModel::NoSnapshot => {
                note("analyze-layout-comparison-no-snapshot", "analyze.layoutComparison.noSnapshot", cx)
            }
            ComparisonModel::NoTarget => {
                note("analyze-layout-comparison-no-target", "analyze.layoutComparison.noTarget", cx)
            }
            ComparisonModel::NoData => {
                note("analyze-layout-comparison-no-data", "analyze.layoutComparison.noData", cx)
            }
            ComparisonModel::Shown(shown) => self.shown_comparison(shown, cx),
        }
    }
}
