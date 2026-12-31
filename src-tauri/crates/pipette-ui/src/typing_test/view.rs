// SPDX-License-Identifier: GPL-2.0-or-later
//! Drawing the screen (TypingTestView.tsx and TypingTestPane.tsx).

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StyleRefinement, Styled as _, TestSupportExt as _, Window, div, px,
};
use pipette_typing_test::config::TypingTestConfig;
use pipette_typing_test::host::Event;
use pipette_typing_test::run_state::RunStatus;
use pipette_typing_test::view_model::{LineSnapshot, row_index_for_word};

use super::guide::{self, Guides};
use super::layout::window_rows;
use super::panel::{PANEL_WIDTH, RAIL_WIDTH};
use super::ports::{lock, now};
use super::screen::{Dialog, TypingScreen};
use super::stats::Figures;
use super::words::{Sizes, WordsElement};
use super::{controls, dialogs, romaji_dialog, weak_spot_dialog};
use crate::components::{Card, cached_view};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_BASE, LINE_XS, RADIUS_LG, REM_PX, TEXT_BASE, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The widest reading window (`max-w-4xl`), in design pixels.
const READING_WIDTH: f32 = 896.;
/// The space between two words (`gap-x-3`).
const WORD_GAP: f32 = 12.;

impl TypingScreen {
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

    /// The keymap under the test, in its card, with the note about layers.
    fn keymap(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let screen = cx.weak_entity();
        let card = Card {
            id: "typing-keymap-card",
            layer_label: self.layer_label.clone(),
            label_color: None,
            selected: None,
            footer_extra: None,
        };
        // A click beside the keys leaves them with the test.
        let back = move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| {
            // Gone only while the screen closes.
            let _ = screen.update(cx, |screen, cx| screen.keep_keys(window, cx));
        };
        div()
            .id("typing-keymap")
            .test_support()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .child(card.render(&self.board, back, None, window, cx))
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

impl TypingScreen {
    /// The dialog open over the screen.
    fn dialog_element(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match self.dialog.as_ref()? {
            Dialog::Name { input, .. } => {
                let input = input.clone();
                dialogs::name(self, input, cx)
            }
            Dialog::Resume => dialogs::resume(self, cx),
            Dialog::Language(dialog) => dialog.clone().into_any_element(),
            Dialog::Comparison(dialog) => dialog.clone().into_any_element(),
            Dialog::History(dialog) => dialog.clone().into_any_element(),
            Dialog::Romaji(scroll) => {
                let scroll = scroll.clone();
                let config = lock(&self.host).config().clone();
                romaji_dialog::render(&config, &scroll, cx)
            }
            Dialog::WeakSpot(scroll) => {
                let scroll = scroll.clone();
                let moment = now(self.clock.as_ref());
                let (config, gate) = {
                    let mut host = lock(&self.host);
                    let gate = host.weak_spot_gate(moment);
                    (host.config().clone(), gate)
                };
                weak_spot_dialog::render(&config, &gate, &scroll, cx)
            }
        })
    }
}

impl Render for TypingScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.options.host.view_only {
            return self.view_only(window, cx);
        }
        self.take_keys(window, cx);
        let (reading, guide) = self.reading(window, cx);
        let (figures, has_log) = {
            let now = now(self.clock.as_ref());
            let host = Arc::clone(&self.host);
            let host = lock(&host);
            let mut figures = Figures::read(&host, now.monotonic_ms);
            figures.comparison = self.comparison(&host);
            (figures, host.last_finished_log().is_some())
        };
        let status = figures.status;
        let finished = status == RunStatus::Finished;
        let palette = cx.palette();

        let mut view = column().gap(space(4.)).px(space(4.)).py(space(4.));
        if !finished {
            view = view.child(reading).children(guide);
        }
        if let Some(timeline) = self.finished_timeline.clone().filter(|_| finished) {
            // The timeline takes the rest of the height.
            view = view
                .flex_1()
                .min_h_0()
                .child(div().flex().flex_col().flex_1().w_full().min_h_0().child(timeline))
                .child(controls::row(self, status, cx));
        } else {
            if finished || self.options.show_stats {
                view = view.child(self.stats(&figures, cx));
            }
            if finished {
                if !has_log {
                    view = view.child(
                        div()
                            .id("typing-timeline-hint")
                            .text_size(TEXT_XS)
                            .line_height(LINE_XS)
                            .text_color(palette.content_muted)
                            .child(cx.t("editor.typingTest.results.timelineConsentHint"))
                            .test_support(),
                    );
                }
                view = view.child(controls::row(self, status, cx));
            }
        }

        let width = Rc::clone(&self.pane_width);
        let screen = cx.entity_id();
        let dialog = self.dialog_element(cx);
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
                (self.board_props.is_some() && self.options.show_keymap && !finished)
                    .then(|| self.keymap(window, cx)),
            )
            .children((!finished && self.options.show_controls).then(|| {
                div().mt(space(2.)).flex().justify_center().w_full().child(controls::row(self, status, cx))
            }));
        let panel = {
            let width = if self.panel_open { PANEL_WIDTH } else { RAIL_WIDTH };
            let style = StyleRefinement::default().flex_none().h_full().w(rem(width));
            cached_view(&self.panel, style, window)
        };
        div()
            .size_full()
            .flex()
            .gap(space(2.))
            .child(panel)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .on_prepaint(move |bounds, _, cx| {
                        if width.replace(Some(bounds.size.width)) != Some(bounds.size.width) {
                            cx.notify(screen);
                        }
                    })
                    .child(test),
            )
            .children(dialog)
            .into_any_element()
    }
}
