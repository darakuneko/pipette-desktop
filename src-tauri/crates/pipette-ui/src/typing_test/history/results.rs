// SPDX-License-Identifier: GPL-2.0-or-later
//! The history's results (HistoryResultsPanel.tsx and
//! HistoryResultsCells.tsx): the filter, the WPM trend, the figures and the
//! table.

use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::*,
};
use pipette_stats::format::{fmt_ms, format_duration};
use pipette_typing_test::history::{
    HistoryTab, ModeFilter, SortColumn, SortDirection, format_condition_label, mode_detail,
};
use pipette_typing_test::results::TypingTestResult;

use super::super::chart::{Chart, Series, line_chart, nice_top};
use super::super::comparison::format_date;
use super::super::missed::heading;
use super::{HistoryDialog, View};
use crate::assets::IconName;
use crate::components::{Button, ButtonVariant, Icon, RemStyled as _, Tooltip};
use crate::i18n::Translate as _;
use crate::keyboard::chart_series_color;
use crate::metrics::{ICON_SM, LINE_SM, LINE_XS, RADIUS, RADIUS_LG, RADIUS_MD, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The widths of the table's columns; the name and mode share the rest.
const DATE: f32 = 150.;
const WPM: f32 = 64.;
const ACCURACY: f32 = 92.;
const HOLD: f32 = 76.;
const DURATION: f32 = 68.;
const PB: f32 = 68.;
const TIMELINE: f32 = 110.;
const DELETE: f32 = 88.;
/// The charts' heights.
pub(super) const TREND_HEIGHT: f32 = 128.;

/// A cell of the table: a fixed width, or a share of the rest.
fn cell(width: Option<f32>) -> gpui_kit::Div {
    let cell = div().px(space(3.)).py(space(1.5)).whitespace_nowrap().overflow_hidden();
    match width {
        Some(width) => cell.w(rem(width)).flex_shrink_0(),
        None => cell.flex_1().min_w_0(),
    }
}

/// A small text button of a row.
fn link(
    id: impl Into<ElementId>,
    text: SharedString,
    color: gpui_kit::Rgba,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(space(2.))
        .py(space(1.))
        .rounded(RADIUS)
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .cursor_pointer()
        .hover(move |style| style.bg(with_alpha(color, 0.1)))
        .on_click(move |_, window, cx| act(window, cx))
        .child(text)
        .test_support()
}

/// A text cut off at the column's width, shown whole on hover.
fn truncated(id: impl Into<ElementId>, text: SharedString) -> impl IntoElement {
    Tooltip::new(id, text.clone(), div().id("text").w_full().truncate().child(text)).w_full()
}

impl HistoryDialog {
    fn figure(label: SharedString, value: String, highlight: bool, cx: &App) -> gpui_kit::Div {
        let palette = cx.palette();
        div()
            .flex()
            .items_end()
            .gap(space(1.5))
            .child(div().text_color(palette.content_muted).child(format!("{label}:")))
            .child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(highlight, |value| value.text_color(palette.accent))
                    .child(value),
            )
    }

    fn filter_row(&self, cx: &mut Context<Self>) -> Option<gpui_kit::Div> {
        let all = || cx.t("editor.typingTest.history.allModes");
        let select = match self.tab {
            HistoryTab::Monkeytype => {
                let choices = ModeFilter::ALL
                    .iter()
                    .map(|&mode| {
                        let name = match mode {
                            ModeFilter::All => all(),
                            _ => cx.t(&format!("editor.typingTest.mode.{}", mode.as_str())),
                        };
                        (mode.as_str().to_owned(), name)
                    })
                    .collect();
                self.select(
                    "typing-history-mode",
                    "editor.typingTest.history.filterMode",
                    choices,
                    self.mode_filter.as_str().to_owned(),
                    |this, chosen| this.mode_filter = ModeFilter::parse(chosen).unwrap_or(ModeFilter::All),
                    cx,
                )
            }
            HistoryTab::Aozora | HistoryTab::Text if !self.shown.texts.is_empty() => {
                let unnamed = cx.t("editor.typingTest.history.unnamed");
                let mut choices = vec![("all".to_owned(), all())];
                choices.extend(self.shown.texts.iter().map(|text| {
                    let name = if text.name.is_empty() { unnamed.clone() } else { text.name.clone().into() };
                    (text.id.clone(), name)
                }));
                self.select(
                    "typing-history-text",
                    "editor.typingTest.history.filterText",
                    choices,
                    self.shown.text.clone(),
                    |this, chosen| this.text_filter = chosen.to_owned(),
                    cx,
                )
            }
            _ => return None,
        };
        Some(div().flex().flex_shrink_0().child(select))
    }

    fn trend(&self, window: &Window, cx: &mut Context<Self>) -> Option<gpui_kit::Div> {
        if self.shown.trend.len() < 2 {
            return None;
        }
        let scheme = cx.color_scheme();
        let series = [
            ("editor.typingTest.history.trendBest", 0., 0),
            ("editor.typingTest.history.trendWorst", 2., 1),
            ("editor.typingTest.history.trendAvg", 1., 2),
        ]
        .map(|(label, color, which)| Series {
            label: cx.t(label),
            color: chart_series_color(color, 3., scheme).to_rgba(),
            points: self
                .shown
                .trend
                .iter()
                .map(|p| (p.day_start_ms, [p.best, p.worst, p.avg][which]))
                .collect(),
        });
        let top = nice_top(self.shown.trend.iter().map(|p| p.best).fold(0., f64::max));
        let zone = self.zone.clone();
        let day: Rc<dyn Fn(f64) -> String> =
            Rc::new(move |ms| zone.parts(ms).map(|p| p.date()).unwrap_or_default());
        let chart = Chart {
            series: series.into(),
            y: (0., top),
            y_label: |v| v.to_string(),
            x_label: Rc::clone(&day),
            x_title: day,
        };
        let tip = self.on_tip(cx);
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(space(2.))
                .child(heading("editor.typingTest.history.wpmTrendTitle", cx))
                .child(line_chart(0, chart, TREND_HEIGHT, tip, window)),
        )
    }

    fn figures(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let stats = self.shown.stats;
        let dialog = cx.entity();
        let export = Button::new("typing-history-export", cx.t("editor.typingTest.history.exportCsv"))
            .variant(ButtonVariant::ToggleInactive)
            .h(rem(32.))
            .px(rem(10.))
            .rounded(RADIUS_MD)
            .text_size(TEXT_XS)
            .items_center()
            .on_click(move |_, _, cx| dialog.update(cx, |this, cx| this.export(cx)));
        let figure =
            |key: &str, value: String, highlight: bool| Self::figure(cx.t(key), value, highlight, cx);
        div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .gap(space(6.))
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .child(figure("editor.typingTest.history.bestWpm", stats.best_wpm.to_string(), true))
            .child(figure("editor.typingTest.history.avgWpm", stats.avg_wpm.to_string(), false))
            .child(figure("editor.typingTest.history.last10Avg", stats.last10_avg.to_string(), false))
            .child(figure("editor.typingTest.history.totalTests", stats.total_tests.to_string(), false))
            .child(figure("editor.typingTest.history.avgAccuracy", format!("{}%", stats.avg_accuracy), false))
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .items_center()
                    .gap(space(2.))
                    .children(self.export_error(cx))
                    .child(export),
            )
    }

    fn export_error(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        self.export_failed.then(|| {
            let text = cx.t("analyze.export.failed");
            div()
                .id("typing-history-export-error")
                .role(Role::Status)
                .aria_label(text.clone())
                .test_support()
                .text_size(TEXT_XS)
                .text_color(cx.palette().danger)
                .child(text)
        })
    }

    fn sort_header(
        &self,
        column: SortColumn,
        label: SharedString,
        width: Option<f32>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (sorted_by, direction) = self.sort;
        let arrow = match direction {
            SortDirection::Asc => " ▲",
            SortDirection::Desc => " ▼",
        };
        let text = if sorted_by == column { format!("{label}{arrow}") } else { label.to_string() };
        cell(width)
            .id(("typing-history-sort", column as usize))
            .truncate()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                let again = this.sort == (column, SortDirection::Desc);
                let direction = if again { SortDirection::Asc } else { SortDirection::Desc };
                this.sort = (column, direction);
                this.confirm_delete = None;
                this.derive(cx);
            }))
            .child(text)
            .test_support()
    }

    fn table_head(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let text = matches!(self.tab, HistoryTab::Aozora | HistoryTab::Text);
        let mode = if text { "editor.typingTest.history.tabText" } else { "editor.typingTest.history.mode" };
        let columns = [
            (SortColumn::Date, "editor.typingTest.history.date", Some(DATE)),
            (SortColumn::Wpm, "editor.typingTest.wpm", Some(WPM)),
            (SortColumn::Kpm, "editor.typingTest.kpm", Some(WPM)),
            (SortColumn::Accuracy, "editor.typingTest.accuracy", Some(ACCURACY)),
            (SortColumn::AvgHold, "editor.typingTest.history.avgHoldAbbr", Some(HOLD)),
            (SortColumn::Mode, mode, None),
            (SortColumn::Duration, "editor.typingTest.time", Some(DURATION)),
        ];
        let headers: Vec<_> = columns
            .into_iter()
            .map(|(column, key, width)| {
                let label = cx.t(key);
                self.sort_header(column, label, width, cx).into_element()
            })
            .collect();
        div()
            .flex()
            .flex_shrink_0()
            .bg(palette.surface_alt)
            .text_color(palette.content_muted)
            .font_weight(FontWeight::BOLD)
            .child(cell(None).truncate().child(cx.t("editor.typingTest.history.name")))
            .children(headers)
            .child(cell(Some(PB)).child(cx.t("editor.typingTest.history.pb")))
            .child(cell(Some(TIMELINE)))
            .child(cell(Some(DELETE)))
    }

    /// The row asking whether to delete, in place of the result's.
    fn confirm_row(&self, at: usize, date: String, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let dialog = cx.entity();
        let confirm = {
            let dialog = dialog.clone();
            let text = cx.t("common.confirmDelete");
            link(("typing-history-delete-confirm", at), text, palette.danger, move |_, cx| {
                dialog.update(cx, |this, cx| this.delete(&date, cx));
            })
        };
        let cancel = link(
            ("typing-history-delete-cancel", at),
            cx.t("common.cancel"),
            palette.content,
            move |_, cx| {
                dialog.update(cx, |this, cx| {
                    this.confirm_delete = None;
                    cx.notify();
                });
            },
        );
        div().flex().justify_end().gap(space(1.5)).px(space(3.)).py(space(1.5)).child(confirm).child(cancel)
    }

    fn row(&self, at: usize, result: &TypingTestResult, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let date = result.date().to_owned();
        let line = div().flex().flex_shrink_0().items_center().border_top_rem(1.);
        let line = line.border_color(with_alpha(palette.edge, 0.5));
        if self.confirm_delete.as_ref() == Some(&date) {
            return line.child(div().w_full().child(self.confirm_row(at, date, cx)));
        }
        let mono = cx.theme().mono_font_family.clone();
        let figure = |width, value: String| cell(Some(width)).font_family(mono.clone()).child(value);
        let dialog = cx.entity();
        let name = result.name().filter(|n| !n.is_empty());
        let shown: SharedString =
            name.map_or_else(|| cx.t("editor.typingTest.history.unnamed"), |name| name.to_owned().into());
        let rename = {
            let dialog = dialog.clone();
            let date = date.clone();
            div()
                .id(("typing-history-rename", at))
                .flex()
                .w_full()
                .items_center()
                .gap(space(1.5))
                .cursor_pointer()
                .text_color(if name.is_some() { palette.content_secondary } else { palette.content_muted })
                .hover(|style| style.text_color(palette.content))
                .child(Icon::new(IconName::SquarePen).size(ICON_SM))
                .child(div().min_w_0().truncate().child(shown.clone()))
                .on_click(move |_, window, cx| {
                    let date = date.clone();
                    dialog.update(cx, |this, cx| this.start_rename(date, window, cx));
                })
                .test_support()
                .into_any_element()
        };
        let rename = Tooltip::new(("typing-history-name-tip", at), shown, rename).w_full();
        let text = matches!(self.tab, HistoryTab::Aozora | HistoryTab::Text);
        let mode: SharedString = if text {
            let detail = mode_detail(result);
            if detail.is_empty() { cx.t("editor.typingTest.history.unnamed") } else { detail.into() }
        } else if result.mode() == Some("tatoeba") {
            format_condition_label(result, &|key| cx.t(key).to_string()).into()
        } else {
            let mode = cx.t(&format!("editor.typingTest.mode.{}", result.mode().unwrap_or("words")));
            let detail = mode_detail(result);
            if detail.is_empty() { mode } else { format!("{mode} {detail}").into() }
        };
        let timeline = result.run_id().filter(|id| self.run_ids.contains(*id)).map(|run_id| {
            let run_id = run_id.to_owned();
            let dialog = dialog.clone();
            let label = cx.t("editor.typingTest.history.timeline.linkLabel");
            link(("typing-history-timeline", at), label, palette.accent, move |_, cx| {
                let run_id = run_id.clone();
                dialog.update(cx, |this, cx| this.open_timeline(run_id, cx));
            })
        });
        let delete = {
            let date = date.clone();
            link(("typing-history-delete", at), cx.t("common.delete"), palette.danger, move |_, cx| {
                let date = date.clone();
                dialog.update(cx, |this, cx| {
                    this.confirm_delete = Some(date);
                    cx.notify();
                });
            })
        };
        let pb = result.get("isPb") == Some(&pipette_js_json::Value::Bool(true));
        line.text_color(palette.content)
            .hover(|style| style.bg(with_alpha(palette.surface_alt, 0.5)))
            .child(cell(None).child(rename))
            .child(cell(Some(DATE)).text_color(palette.content_muted).child(format_date(result, &self.zone)))
            .child(
                figure(WPM, result.wpm().to_string())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.accent),
            )
            .child(
                figure(WPM, result.kpm().to_string())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.accent),
            )
            .child(figure(ACCURACY, format!("{}%", result.accuracy())))
            .child(figure(HOLD, fmt_ms(result.avg_hold_ms())).text_color(palette.content_muted))
            .child(
                cell(None)
                    .text_color(palette.content_muted)
                    .child(truncated(("typing-history-mode-text", at), mode)),
            )
            .child(
                figure(DURATION, format_duration(result.duration_seconds()))
                    .text_color(palette.content_muted),
            )
            .child(
                cell(Some(PB))
                    .children(pb.then(|| Icon::new(IconName::Trophy).size(rem(14.)).color(palette.warning))),
            )
            .child(cell(Some(TIMELINE)).children(timeline))
            .child(cell(Some(DELETE)).child(delete))
    }

    fn table(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let sorted = self.shown.sorted.clone();
        let rows: Vec<_> = sorted.iter().enumerate().map(|(at, result)| self.row(at, result, cx)).collect();
        let empty = rows.is_empty().then(|| {
            div()
                .flex()
                .justify_center()
                .p(space(6.))
                .text_size(TEXT_SM)
                .text_color(palette.content_muted)
                .child(cx.t("editor.typingTest.history.noResults"))
        });
        let head = (!rows.is_empty()).then(|| self.table_head(cx));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(rem(192.))
            .rounded(RADIUS_LG)
            .border_rem(1.)
            .border_color(palette.edge)
            .overflow_hidden()
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .children(head)
            .child(
                div()
                    .id("typing-history-rows")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.table_scroll)
                    .children(rows)
                    .children(empty)
                    .test_support(),
            )
    }

    pub(super) fn results_view(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        debug_assert_eq!(self.view, View::Results);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(space(3.))
            .children(self.filter_row(cx))
            .children(self.trend(window, cx))
            .child(self.figures(cx))
            .child(self.table(cx))
            .into_any_element()
    }
}
