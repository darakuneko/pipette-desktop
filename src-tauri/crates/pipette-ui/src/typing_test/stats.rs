// SPDX-License-Identifier: GPL-2.0-or-later
//! The figures of the run below the reading window
//! (TypingTestStatsRow.tsx), with their change against the baseline.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};
use pipette_i18n::Args;
use pipette_stats::kspc::format_kspc;
use pipette_typing_test::config::{Mode, TypingTestConfig};
use pipette_typing_test::errors::error_class_group;
use pipette_typing_test::history::{
    BaselineKind, ComparisonBaseline, ComparisonStats, compute_comparison, condition_key,
};
use pipette_typing_test::host::TypingTestHost;
use pipette_typing_test::metrics::TypingTestMetrics;
use pipette_typing_test::missed::sorted_mistake_entries;
use pipette_typing_test::run_state::RunStatus;
use pipette_typing_test::view_model::{char_progress, display_seconds};

use super::comparison::delta;
use super::ports::now;
use super::screen::TypingScreen;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_LG, LINE_SM, LINE_XS, TEXT_LG, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// The figures the stats row and the completion screen show.
pub(super) struct Figures {
    pub status: RunStatus,
    pub metrics: TypingTestMetrics,
    /// Characters for imported texts and sentences, words otherwise.
    pub progress: (usize, usize),
    pub in_chars: bool,
    pub time: f64,
    pub quote_source: Option<SharedString>,
    pub mistakes: Vec<SharedString>,
    pub errors: Option<[f64; 3]>,
    pub comparison: Option<ComparisonStats>,
}

/// The comparison last computed and what it was computed from.
pub(super) struct Compared {
    condition: String,
    baseline: ComparisonBaseline,
    start: Option<u64>,
    results: u64,
    stats: Option<ComparisonStats>,
}

impl Figures {
    pub(super) fn read(host: &TypingTestHost, mono_ms: f64) -> Self {
        let state = host.state();
        let config: &TypingTestConfig = host.config();
        let metrics = host.metrics(mono_ms);
        let in_chars = matches!(config.mode, Mode::FileImport { .. } | Mode::Tatoeba { .. });
        let progress = char_progress(state, config).unwrap_or((state.current_word_index, state.words.len()));
        let finished = state.status == RunStatus::Finished;
        let quote_source = (finished && matches!(config.mode, Mode::Quote { .. }))
            .then(|| state.current_quote.as_ref().map(|q| q.source.to_string_lossy().into()))
            .flatten();
        let mistakes = if finished {
            sorted_mistake_entries(&state.mistakes)
                .iter()
                .map(|(key, count)| format!("{}:{count}", key.to_string_lossy()).into())
                .collect()
        } else {
            Vec::new()
        };
        let errors = finished
            .then(|| host.finished_result().and_then(error_class_group))
            .flatten()
            .map(|e| [e.substitutions, e.omissions, e.insertions]);
        Self {
            status: state.status,
            metrics,
            progress,
            in_chars,
            time: display_seconds(config, metrics.elapsed_seconds, metrics.remaining_seconds),
            quote_source,
            mistakes,
            errors,
            comparison: None,
        }
    }
}

/// `m:ss`.
fn format_time(seconds: f64) -> String {
    let total = seconds.max(0.) as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

impl TypingScreen {
    /// The figures of the baseline chosen for the run's condition: the
    /// keyboard's own results, or any keyboard's for a pinned one. A run is
    /// not compared with itself.
    pub(super) fn comparison(&mut self, host: &TypingTestHost) -> Option<ComparisonStats> {
        let state = host.state();
        let active = Some(state.weak_spot_profile.is_some());
        let condition = condition_key(host.config(), host.language(), active);
        let baseline = self.baseline(&condition);
        let results =
            if baseline.kind == BaselineKind::Pinned { self.pool.as_slice() } else { host.history() };
        let start = state.start_time.map(f64::to_bits);
        let seen = self.results_version;
        if let Some(last) = &self.compared
            && last.condition == condition
            && last.baseline == baseline
            && last.start == start
            && last.results == seen
        {
            return last.stats;
        }
        // The results are dated on the wall clock, the run's start is not.
        let before = state.start_time.map(|start| {
            let now = now(self.clock.as_ref());
            now.wall_ms - (now.monotonic_ms - start)
        });
        let stats = compute_comparison(results, host.config(), host.language(), &baseline, before, active);
        self.compared = Some(Compared { condition, baseline, start, results: seen, stats });
        stats
    }

    pub(super) fn stats(&self, figures: &Figures, cx: &Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let shows = matches!(figures.status, RunStatus::Running | RunStatus::Finished | RunStatus::Paused);
        let mono = cx.theme().mono_font_family.clone();
        let change = |current: f64, baseline: f64, suffix: &str| {
            let (text, ahead) = delta(current, baseline, suffix);
            let color = match ahead {
                Some(true) => palette.success,
                Some(false) => palette.danger,
                None => palette.content_muted,
            };
            div()
                .font_family(mono.clone())
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(color)
                .child(text)
        };
        // The room beside a compared figure is kept while nothing shows.
        let compared = |current: f64, baseline: fn(&ComparisonStats) -> f64, suffix: &'static str| {
            figures.comparison.as_ref().map(|stats| {
                div()
                    .flex()
                    .items_end()
                    .pb(rem(3.))
                    .min_w(rem(48.))
                    .children(shows.then(|| change(current, baseline(stats), suffix)))
            })
        };
        let figure = |id: &'static str, label: &str, value: String, accent: bool| {
            // The label sits on the baseline of the larger figure.
            let value: SharedString = if shows { value.into() } else { "-".into() };
            div()
                .flex()
                .items_end()
                .gap(space(1.5))
                .child(div().pb(rem(3.)).text_color(palette.content_muted).child(format!("{}:", cx.t(label))))
                .child(
                    div()
                        .id(id)
                        .test_support()
                        .aria_label(value.clone())
                        .font_family(mono.clone())
                        .text_size(TEXT_LG)
                        .line_height(LINE_LG)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if accent { palette.accent } else { palette.content })
                        .child(value),
                )
        };
        let m = &figures.metrics;
        let (current, total) = figures.progress;
        let progress = cx.t_args(
            "editor.typingTest.wordCount",
            &Args::new().with("current", current).with("total", total),
        );
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap(space(8.))
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .child(figure("typing-wpm", "editor.typingTest.wpm", m.wpm.to_string(), true).children(compared(
                m.wpm,
                |s| s.wpm,
                "",
            )))
            .child(figure("typing-kpm", "editor.typingTest.kpm", m.kpm.to_string(), true).children(compared(
                m.kpm,
                |s| s.kpm,
                "",
            )))
            .child(
                figure("typing-accuracy", "editor.typingTest.accuracy", format!("{}%", m.accuracy), false)
                    .children(compared(m.accuracy, |s| s.accuracy, "%")),
            )
            .child(figure(
                "typing-kspc",
                "editor.typingTest.kspc",
                m.kspc.map_or_else(|| "-".to_owned(), format_kspc),
                false,
            ))
            .child(figure("typing-time", "editor.typingTest.time", format_time(figures.time), false))
            .child(figure(
                "typing-progress",
                if figures.in_chars { "editor.typingTest.chars" } else { "editor.typingTest.words" },
                progress.to_string(),
                false,
            ))
            .children(figures.quote_source.clone().map(|source| {
                div().italic().text_color(palette.content_muted).child(
                    cx.t_args(
                        "editor.typingTest.quoteSource",
                        &Args::new().with("source", source.to_string()),
                    ),
                )
            }));
        let small = || {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap_x(space(3.))
                .gap_y(space(1.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_muted)
        };
        let mistakes = (!figures.mistakes.is_empty()).then(|| {
            let label = format!("{}:", cx.t("editor.typingTest.results.mistakesLabel"));
            small().child(label).children(
                figures.mistakes.iter().map(|entry| div().font_family(mono.clone()).child(entry.clone())),
            )
        });
        let errors = figures.errors.map(|[substitutions, omissions, insertions]| {
            let line = |key: &str, count: f64| cx.t_args(key, &Args::new().with("count", count));
            small()
                .child(line("editor.typingTest.results.errorSubstitutions", substitutions))
                .child(line("editor.typingTest.results.errorOmissions", omissions))
                .child(line("editor.typingTest.results.errorInsertions", insertions))
        });
        div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .gap(space(2.))
            .child(row)
            .children(mistakes)
            .children(errors)
            .into_any_element()
    }
}
