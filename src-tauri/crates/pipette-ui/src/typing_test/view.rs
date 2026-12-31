// SPDX-License-Identifier: GPL-2.0-or-later
//! Drawing the screen (TypingTestView.tsx and TypingTestPane.tsx).

use std::rc::Rc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};
use pipette_i18n::Args;
use pipette_stats::kspc::format_kspc;
use pipette_typing_test::config::{Mode, TypingTestConfig};
use pipette_typing_test::errors::error_class_group;
use pipette_typing_test::host::{Event, TypingTestHost};
use pipette_typing_test::metrics::TypingTestMetrics;
use pipette_typing_test::missed::sorted_mistake_entries;
use pipette_typing_test::run_state::RunStatus;
use pipette_typing_test::view_model::{LineSnapshot, char_progress, display_seconds, row_index_for_word};

use super::guide::{self, Guides};
use super::layout::window_rows;
use super::ports::{lock, now};
use super::screen::{Dialog, TypingScreen};
use super::words::{Sizes, WordsElement};
use super::{controls, dialogs};
use crate::components::RemStyled as _;
use crate::i18n::Translate as _;
use crate::keyboard::keyboard;
use crate::metrics::{
    LINE_BASE, LINE_LG, LINE_SM, LINE_XS, RADIUS_LG, RADIUS_XL, REM_PX, TEXT_BASE, TEXT_LG, TEXT_SM, TEXT_XS,
    rem, space,
};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The widest reading window (`max-w-4xl`), in design pixels.
const READING_WIDTH: f32 = 896.;
/// The space between two words (`gap-x-3`).
const WORD_GAP: f32 = 12.;
/// The narrowest keymap card (`min-w-keyboard-pane`).
const CARD_MIN_WIDTH: f32 = 280.;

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
}

impl Figures {
    fn read(host: &TypingTestHost, mono_ms: f64) -> Self {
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
        }
    }
}

/// `m:ss`.
fn format_time(seconds: f64) -> String {
    let total = seconds.max(0.) as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

impl TypingScreen {
    fn stats(&self, figures: &Figures, cx: &Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let shows = matches!(figures.status, RunStatus::Running | RunStatus::Finished | RunStatus::Paused);
        let mono = cx.theme().mono_font_family.clone();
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
            .child(figure("typing-wpm", "editor.typingTest.wpm", m.wpm.to_string(), true))
            .child(figure("typing-kpm", "editor.typingTest.kpm", m.kpm.to_string(), true))
            .child(figure("typing-accuracy", "editor.typingTest.accuracy", format!("{}%", m.accuracy), false))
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

    /// The reading window, its guide rows and the width it took.
    fn reading(&mut self, window: &mut Window, cx: &mut Context<Self>) -> (AnyElement, Option<AnyElement>) {
        let palette = cx.palette();
        let zoom = window.rem_size().as_f32() / REM_PX;
        let font = gpui_kit::font(cx.theme().mono_font_family.clone());
        let font_size = px(self.options.font_size * zoom);
        let row_height = font_size * 1.5;
        let lines = self.options.lines.max(1) as usize;
        let pane = self.pane_width.get().unwrap_or_else(|| window.viewport_size().width);
        let padding = space(8.).to_pixels(window.rem_size());
        // What the view's own padding leaves.
        let pane = (pane - padding).max(px(0.));
        let width = px(READING_WIDTH * zoom).min(pane);
        let gap = px(WORD_GAP * zoom);

        let moment = now(self.clock.as_ref());
        let mut host = lock(&self.host);
        let romaji = host.romaji_guide();
        let kana = host.kana_guide();
        let kana_completed =
            romaji.as_ref().map(|g| g.kana_completed).or(kana.as_ref().map(|g| g.kana_completed));
        let line_end = kana_completed.is_none() || romaji_detail_line_end(host.config());
        let window_focused = host.window_focused();
        let state = host.state();
        let mut cache = self.layout.borrow_mut();
        let sizes = Sizes { font: font.clone(), font_size, width: width.as_f32(), gap: gap.as_f32() };
        let built = cache.built;
        cache.update(state, kana_completed, line_end, sizes, window);
        let layout = Rc::clone(&cache.layout);
        let relaid = (cache.built != built).then(|| LineSnapshot {
            run_id: state.run_id.clone(),
            word_count: state.words.len(),
            lines: Some(layout.lines.clone()),
        });
        let current = row_index_for_word(&layout.lines, state.current_word_index);
        let (height, first_row) =
            window_rows(&layout, current, lines, row_height.as_f32(), row_height.as_f32() * lines as f32);
        let status = state.status;
        let empty = state.words.is_empty();
        let guides = Guides {
            romaji,
            kana,
            current_word: state.current_word_index,
            ime_detected: self.composition.ime_detected(),
        };
        let guide = (status != RunStatus::Finished).then(|| {
            let advance = cache.advances.width('m', window).max(1.);
            guide::rows(guides, &layout.lines, width, pane, font_size, advance, cx)
        });
        let guide = guide.flatten();
        drop(cache);
        // The run log records the lines the words are shown in.
        if let Some(lines) = relaid {
            self.keeper.keep(&host.handle(Event::Lines(Some(lines)), moment));
        }
        drop(host);
        if status == RunStatus::Finished {
            return (div().into_any_element(), None);
        }

        let caret_visible = status != RunStatus::Waiting || self.blink_on;
        let content = if status == RunStatus::Countdown {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(palette.content_muted)
                .child(cx.t("editor.typingTest.loading"))
                .into_any_element()
        } else if empty {
            div().into_any_element()
        } else {
            WordsElement {
                host: std::sync::Arc::clone(&self.host),
                layout: Rc::clone(&layout),
                cache: Rc::clone(&self.layout),
                screen: cx.entity(),
                focus: self.focus.clone(),
                kana_completed,
                font,
                font_size,
                row_height,
                gap,
                first_row,
                rows: (height / row_height.as_f32()).ceil() as usize,
                caret_visible,
                caret: Rc::clone(&self.caret_bounds),
                zoom,
            }
            .element()
            .into_any_element()
        };
        let paused = (status == RunStatus::Running && !window_focused).then(|| {
            div()
                .id("typing-paused")
                .test_support()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(RADIUS_LG)
                .bg(with_alpha(palette.surface, 0.8))
                .text_size(TEXT_BASE)
                .line_height(LINE_BASE)
                .text_color(palette.content_muted)
                .child(cx.t("editor.typingTest.paused"))
        });
        let reading = div()
            .id("typing-words")
            .test_support()
            .relative()
            .flex_none()
            .w(width)
            .h(px(height))
            .overflow_hidden()
            .child(content)
            .children(paused)
            .into_any_element();
        (reading, guide)
    }

    /// The keymap under the test, in its card.
    fn keymap(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let card = div()
            .flex()
            .flex_col()
            .items_center()
            .min_w(rem(CARD_MIN_WIDTH))
            .rounded(RADIUS_XL)
            .border_rem(2.)
            .border_color(palette.edge_subtle)
            .bg(palette.surface_alt)
            .px(space(5.))
            .pt(space(3.))
            .pb(space(2.))
            .child(keyboard(&self.board, window, cx))
            .child(
                div()
                    .w_full()
                    .px(rem(5.))
                    .text_size(TEXT_XS)
                    .line_height(TEXT_XS)
                    .text_color(palette.content_muted)
                    .child(self.layer_label.clone()),
            );
        div()
            .id("typing-keymap")
            .test_support()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .child(card)
            .child(
                div()
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(palette.content_muted)
                    .child(cx.t("editor.typingTest.layerNote")),
            )
            .into_any_element()
    }
}

/// Whether Enter is needed at line ends while a romaji or kana guide judges
/// the keys.
fn romaji_detail_line_end(config: &TypingTestConfig) -> bool {
    pipette_typing_test::romaji::input::romaji_detail(config).and_then(|d| d.line_end_enter) != Some(false)
}

fn column() -> Div {
    div().flex().flex_col().items_center().w_full()
}

impl Render for TypingScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (reading, guide) = self.reading(window, cx);
        let (figures, has_log) = {
            let now = now(self.clock.as_ref());
            let host = lock(&self.host);
            (Figures::read(&host, now.monotonic_ms), host.last_finished_log().is_some())
        };
        let status = figures.status;
        let finished = status == RunStatus::Finished;
        let palette = cx.palette();

        let mut view = column().gap(space(4.)).px(space(4.)).py(space(4.));
        if !finished {
            view = view.child(reading).children(guide);
        }
        if finished || self.options.show_stats {
            view = view.child(self.stats(&figures, cx));
        }
        if finished {
            if !has_log {
                view = view.child(
                    div()
                        .text_size(TEXT_XS)
                        .line_height(LINE_XS)
                        .text_color(palette.content_muted)
                        .child(cx.t("editor.typingTest.results.timelineConsentHint")),
                );
            }
            view = view.child(controls::row(self, status, cx));
        }

        let width = Rc::clone(&self.pane_width);
        let screen = cx.entity_id();
        let dialog = match &self.dialog {
            Some(Dialog::Name { input, .. }) => Some(dialogs::name(self, input.clone(), cx)),
            Some(Dialog::Resume) => Some(dialogs::resume(self, cx)),
            None => None,
        };
        // The dialogs stay outside: the test's keys and its hold on Tab are
        // not for them.
        let test = column()
            .id("typing-test")
            .test_support()
            .key_context(super::KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .size_full()
            .overflow_hidden()
            .child(view)
            .children(
                (self.has_board && self.options.show_keymap && !finished).then(|| self.keymap(window, cx)),
            )
            .children((!finished && self.options.show_controls && !self.options.host.view_only).then(|| {
                div().mt(space(2.)).flex().justify_center().w_full().child(controls::row(self, status, cx))
            }));
        div()
            .size_full()
            .on_prepaint(move |bounds, _, cx| {
                if width.replace(Some(bounds.size.width)) != Some(bounds.size.width) {
                    cx.notify(screen);
                }
            })
            .child(test)
            .children(dialog)
    }
}
