// SPDX-License-Identifier: GPL-2.0-or-later
//! The history's analysis (HistorySections.tsx): the accuracy trend of a
//! condition, the most missed characters and the mix of errors.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
};
use pipette_stats::benchmarks::{
    BENCHMARK_INSERTION_RATE_PCT, BENCHMARK_OMISSION_RATE_PCT, BENCHMARK_SUBSTITUTION_RATE_PCT,
    BenchmarkPositionLabel, BenchmarkStat, benchmark_position,
};
use pipette_stats::kspc::format_kspc;
use pipette_typing_test::errors::ErrorClassCounts;
use pipette_typing_test::history::accuracy_trend;
use pipette_typing_test::missed::merge_missed_details;

use super::super::chart::{Chart, Series, line_chart};
use super::super::missed::{self, heading};
use super::{HistoryDialog, View};
use crate::components::Tooltip;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, RADIUS, TEXT_2XS, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

const TREND_HEIGHT: f32 = 160.;
/// The height of the ranking of mistakes before it scrolls.
const RANKING_HEIGHT: f32 = 224.;
/// The widths of the error mix's columns.
const KIND: f32 = 104.;
const RATE: f32 = 64.;

fn section(title: &str, cx: &gpui_kit::App) -> gpui_kit::Div {
    div().flex().flex_col().flex_shrink_0().gap(space(2.)).child(heading(title, cx))
}

fn note(key: &str, cx: &gpui_kit::App) -> gpui_kit::Div {
    div().text_size(TEXT_XS).line_height(LINE_XS).text_color(cx.palette().content_muted).child(cx.t(key))
}

impl HistoryDialog {
    fn accuracy(&self, window: &Window, cx: &mut Context<Self>) -> Option<gpui_kit::Div> {
        let condition = self.shown.conditions.iter().find(|c| c.key == self.shown.condition)?;
        let title = "editor.typingTest.history.accuracyTrendTitle";
        let (points, low) = accuracy_trend(&condition.results);
        if points.len() < 2 {
            return Some(section(title, cx));
        }
        let zone = self.zone.clone();
        let day: Rc<dyn Fn(f64) -> String> =
            Rc::new(move |ms| zone.parts(ms).map(|p| p.date()).unwrap_or_default());
        let zone = self.zone.clone();
        let moment: Rc<dyn Fn(f64) -> String> = Rc::new(move |ms| {
            zone.parts(ms)
                .map(|p| format!("{} {:02}:{:02}:{:02}", p.date(), p.hour, p.minute, p.second))
                .unwrap_or_default()
        });
        let chart = Chart {
            series: vec![Series {
                label: cx.t("editor.typingTest.accuracy"),
                color: cx.palette().accent,
                points: points.iter().map(|p| (p.timestamp_ms, p.accuracy)).collect(),
            }],
            y: (low, 100.),
            y_label: |v| format!("{v}%"),
            x_label: day,
            x_title: moment,
        };
        let tip = self.on_tip(cx);
        Some(section(title, cx).child(line_chart(1, chart, TREND_HEIGHT, tip, window)))
    }

    fn ranking(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.shown.tab.is_empty() {
            return None;
        }
        let title = "editor.typingTest.history.mistakeRankingTitle";
        let runs =
            self.shown.tab.iter().filter_map(|r| self.details.get(r.run_id()?).and_then(Option::as_ref));
        let details = merge_missed_details(runs);
        let shown = missed::Table {
            id: "typing-history-missed",
            title,
            height: RANKING_HEIGHT,
            framed: true,
            scroll: &self.missed_scroll,
        };
        let table = missed::table(shown, &self.shown.mistakes, &details, cx);
        Some(table.unwrap_or_else(|| {
            section(title, cx)
                .child(note("editor.typingTest.history.mistakeRankingEmpty", cx))
                .into_any_element()
        }))
    }

    fn error_row(
        kind: &'static str,
        rate: f64,
        stat: BenchmarkStat,
        cx: &gpui_kit::App,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let key = |part: &str| format!("editor.typingTest.history.errorMix{part}{kind}");
        let tip = format!("{}\n\n{}", cx.t(&key("Desc")), cx.t(&key("Advice")));
        let label = div().id("label").text_color(palette.content_muted).child(cx.t(&key("Label")));
        let verdict = benchmark_position(rate, stat).map(|position| {
            let color = match position.label {
                BenchmarkPositionLabel::Above => palette.warning,
                BenchmarkPositionLabel::FarAbove => palette.danger,
                _ => palette.success,
            };
            div()
                .rounded(RADIUS)
                .px(space(2.))
                .py(space(0.5))
                .bg(with_alpha(color, 0.2))
                .text_color(color)
                .font_weight(FontWeight::MEDIUM)
                .child(cx.t(&format!("analyze.benchmark.positionRateShort.{}", position.label.as_str())))
        });
        let number =
            |value: f64| div().w(rem(RATE)).flex().justify_end().child(format!("{}%", format_kspc(value)));
        div()
            .id(("typing-error-mix", kind.len()))
            .flex()
            .items_center()
            .gap(space(2.))
            .child(div().w(rem(KIND)).child(Tooltip::new(SharedString::from(kind), tip, label)))
            .child(number(rate).text_color(palette.content))
            .child(number(stat.mean).text_color(palette.content_muted))
            .child(div().flex().children(verdict))
            .test_support()
    }

    fn error_mix(&self, cx: &mut Context<Self>) -> Option<gpui_kit::Div> {
        if self.shown.tab.is_empty() {
            return None;
        }
        let title = "editor.typingTest.history.errorMixTitle";
        let Some(totals) = self.shown.errors else {
            return Some(section(title, cx).child(note("editor.typingTest.history.errorMixEmpty", cx)));
        };
        let palette = cx.palette();
        let ErrorClassCounts { substitutions, omissions, insertions, target_chars } = totals;
        let column = |key: &str| SharedString::from(cx.t(key).to_uppercase());
        let head = div()
            .flex()
            .gap(space(2.))
            .text_size(TEXT_2XS)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.content_muted)
            .child(div().w(rem(KIND)).child(column("editor.typingTest.history.errorMixColumnType")))
            .child(
                div()
                    .w(rem(RATE))
                    .flex()
                    .justify_end()
                    .child(column("editor.typingTest.history.errorMixColumnYou")),
            )
            .child(
                div()
                    .w(rem(RATE))
                    .flex()
                    .justify_end()
                    .child(column("editor.typingTest.history.errorMixColumnPopAvg")),
            );
        let rows = [
            ("Substitution", substitutions, BENCHMARK_SUBSTITUTION_RATE_PCT),
            ("Omission", omissions, BENCHMARK_OMISSION_RATE_PCT),
            ("Insertion", insertions, BENCHMARK_INSERTION_RATE_PCT),
        ]
        .map(|(kind, count, stat)| Self::error_row(kind, count / target_chars * 100., stat, cx));
        Some(
            section(title, cx).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(space(1.))
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .child(head)
                    .children(rows),
            ),
        )
    }

    pub(super) fn analysis_view(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        debug_assert_eq!(self.view, View::Analysis);
        let accuracy = self.accuracy(window, cx);
        let ranking = self.ranking(cx);
        let errors = self.error_mix(cx);
        div()
            .id("typing-history-analysis-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.analysis_scroll)
            .gap(space(3.))
            .children(accuracy)
            .children(ranking.map(|ranking| div().flex_shrink_0().child(ranking)))
            .children(errors)
            .test_support()
            .into_any_element()
    }
}
