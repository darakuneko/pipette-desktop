// SPDX-License-Identifier: GPL-2.0-or-later
//! A run's keystroke timeline (KeystrokeTimelinePanel.tsx,
//! LineTimelineRow.tsx and word-timeline-row.tsx): the figures, a zoomable
//! row per line or word, and the missed characters. Shown over the history
//! and on the finished screen.

mod rows;

use std::rc::Rc;

use gpui_kit::{
    AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, canvas, div, px,
};
use pipette_keycodes::KeycodeTable;
use pipette_stats::format::SummaryItem;
use pipette_typing_test::missed::{MissedDetails, build_missed_details};
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::timeline::{TimelineFillKind, TimelineModel, timeline_stat_items};

use super::missed::{self, heading};
use super::tip::{self, OnTip, Tip};
use crate::assets::IconName;
use crate::components::{Icon, RemStyled as _, Slider, SliderEvent, SliderState, Tooltip};
use crate::i18n::Translate as _;
use crate::metrics::{
    ICON_SM, LINE_LG, LINE_SM, LINE_XS, REM_PX, TEXT_2XS, TEXT_LG, TEXT_SM, TEXT_XS, space,
};
use crate::metrics::{RADIUS, RADIUS_MD};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The narrowest the rows are drawn at, in design pixels.
const MIN_CANVAS: f32 = 480.;
/// The furthest zoom, in percent of the fit.
const ZOOM_MAX: f32 = 1000.;
const ZOOM_STEP: f32 = 5.;
/// The height of the missed table before it scrolls.
const MISSED_HEIGHT: f32 = 160.;

pub(super) struct TimelinePanel {
    log: Rc<RunKeystrokeLog>,
    result: Option<TypingTestResult>,
    model: TimelineModel,
    stats: Vec<SummaryItem>,
    missed: MissedDetails,
    zoom: Entity<SliderState>,
    factor: f32,
    /// The width of the rows' scroll area, as last laid out.
    width: Pixels,
    scroll: ScrollHandle,
    missed_scroll: ScrollHandle,
    tip: Option<Tip>,
    _zoom: Subscription,
}

impl TimelinePanel {
    pub(super) fn new(
        log: Rc<RunKeystrokeLog>,
        result: Option<TypingTestResult>,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = TimelineModel::new(&log, &KeycodeTable::default());
        let stats = timeline_stat_items(result.as_ref(), &model.summary, &log);
        let missed = build_missed_details(&log);
        let zoom = cx.new(|_| SliderState::new().min(100.).max(ZOOM_MAX).step(ZOOM_STEP).default_value(100.));
        let subscription = cx.subscribe(&zoom, |this, _, event: &SliderEvent, cx| {
            let SliderEvent::Change(value) = event else { return };
            this.factor = value.end() / 100.;
            cx.notify();
        });
        Self {
            log,
            result,
            model,
            stats,
            missed,
            zoom,
            factor: 1.,
            width: px(0.),
            scroll: ScrollHandle::new(),
            missed_scroll: ScrollHandle::new(),
            tip: None,
            _zoom: subscription,
        }
    }

    /// The run the panel shows.
    pub(super) fn run_id(&self) -> &str {
        &self.log.run_id
    }

    /// Takes the saved result of the run, or its new name.
    pub(super) fn set_result(&mut self, result: Option<TypingTestResult>, cx: &mut Context<Self>) {
        if self.result != result {
            self.stats = timeline_stat_items(result.as_ref(), &self.model.summary, &self.log);
            self.result = result;
            cx.notify();
        }
    }

    fn on_tip(&self, cx: &mut Context<Self>) -> OnTip {
        let panel = cx.entity().downgrade();
        Rc::new(move |source, next, cx| {
            // Gone with the panel.
            let _ = panel.update(cx, |this, cx| {
                if tip::take(&mut this.tip, source, next) {
                    cx.notify();
                }
            });
        })
    }

    fn cards(&self, cx: &Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let cards = self.stats.iter().enumerate().map(|(at, item)| {
            let label = SharedString::from(cx.t(item.label_key).to_uppercase());
            let card = div()
                .id(("typing-timeline-stat", at))
                .flex()
                .flex_col()
                .w_full()
                .h_full()
                .gap(space(0.5))
                .rounded(RADIUS_MD)
                .border_rem(1.)
                .border_color(palette.edge)
                .bg(palette.surface)
                .px(space(3.))
                .py(space(2.))
                .child(
                    div()
                        .truncate()
                        .text_size(TEXT_2XS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.content_muted)
                        .child(label),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(space(1.))
                        .child(
                            div()
                                .text_size(TEXT_LG)
                                .line_height(LINE_LG)
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.content)
                                .child(item.value.clone()),
                        )
                        .children(item.unit.clone().map(|unit| {
                            div().text_size(TEXT_XS).text_color(palette.content_muted).child(unit)
                        })),
                )
                .test_support()
                .into_any_element();
            match item.description_key {
                // A column, so that the card stays as wide as its cell.
                Some(key) => Tooltip::new(("typing-timeline-stat-tip", at), cx.t(key), card)
                    .flex()
                    .flex_col()
                    .into_any_element(),
                None => card,
            }
        });
        div().grid().grid_cols(4).flex_shrink_0().gap(space(2.)).children(cards)
    }

    fn legend(&self, cx: &Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let lines = self.model.line_model.is_some();
        let items = TimelineFillKind::ALL.iter().enumerate().map(|(at, &kind)| {
            let (label, tooltip) = match kind {
                TimelineFillKind::Blank if lines => (
                    "editor.typingTest.history.timeline.legend.blankLine",
                    Some("editor.typingTest.history.timeline.legend.blankLineTooltip"),
                ),
                TimelineFillKind::LeadIn if lines => {
                    ("editor.typingTest.history.timeline.legend.leadInLine", None)
                }
                _ => (kind.label_key(), kind.tooltip_key()),
            };
            let swatch = rows::fill(kind, cx);
            let swatch = if kind == TimelineFillKind::Blank { with_alpha(swatch, 0.4) } else { swatch };
            let text = div().id("legend").child(cx.t(label));
            let text = match tooltip {
                Some(key) => Tooltip::new(("typing-timeline-legend", at), cx.t(key), text).into_any_element(),
                None => text.into_any_element(),
            };
            div()
                .flex()
                .items_center()
                .gap(space(1.5))
                .text_size(TEXT_2XS)
                .text_color(palette.content_secondary)
                .child(div().size(space(2.5)).rounded(RADIUS).bg(swatch))
                .child(text)
        });
        let notes = format!(
            "{}\n{}",
            cx.t("editor.typingTest.history.timeline.legend.correctedNote"),
            cx.t("editor.typingTest.history.timeline.axisNote"),
        );
        let info = div()
            .id("info")
            .p(space(1.))
            .rounded(RADIUS)
            .aria_label(cx.t("editor.typingTest.history.timeline.legend.infoAriaLabel"))
            .child(Icon::new(IconName::Info).size(ICON_SM).color(palette.content_muted));
        div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .gap(space(3.))
            .children(items)
            .child(div().ml_auto().child(Tooltip::new("typing-timeline-notes", notes, info)))
    }

    /// The width the rows are drawn at, in window pixels.
    fn canvas_width(&self, window: &Window) -> Pixels {
        let zoom = window.rem_size().as_f32() / REM_PX;
        // The scroll area's own padding is not part of the rows.
        let fit = (self.width - px(16. * zoom)).max(px(MIN_CANVAS * zoom));
        fit * self.factor
    }
}

impl Render for TimelinePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let panel = cx.entity();
        // The rows are as wide as what they are laid out in, known one frame
        // late.
        let measure = canvas(
            move |bounds, _, cx| {
                let width = bounds.size.width;
                if panel.read(cx).width != width {
                    let panel = panel.clone();
                    cx.defer(move |cx| {
                        panel.update(cx, |this, cx| {
                            this.width = width;
                            cx.notify();
                        });
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        let width = self.canvas_width(window);
        let tip = self.on_tip(cx);
        let rows = rows::rows(&self.model, &self.log, width, &self.scroll, tip, window, cx);
        let zoom_row = (self.model.active_max_display_ms() > 0.).then(|| {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(space(3.))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .line_height(LINE_SM)
                        .text_color(palette.content_secondary)
                        .child(cx.t("editor.typingTest.history.timeline.zoom.label")),
                )
                .child(Slider::new(
                    "typing-timeline-zoom",
                    &self.zoom,
                    cx.t("editor.typingTest.history.timeline.zoom.aria"),
                ))
        });
        let timeline = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(space(3.))
            .rounded(RADIUS_MD)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface)
            .p(space(3.))
            .child(heading("editor.typingTest.history.timeline.modalTitle", cx))
            .children(zoom_row)
            .child(self.legend(cx))
            .child(
                div().flex().flex_col().flex_1().min_h_0().relative().child(measure).child(
                    div()
                        .id("typing-timeline-rows")
                        .flex_1()
                        .min_h_0()
                        .overflow_scroll()
                        .track_scroll(&self.scroll)
                        .p(space(2.))
                        .child(rows)
                        .test_support(),
                ),
            );
        let mistakes = self.result.as_ref().and_then(TypingTestResult::mistakes);
        let missed_box = mistakes
            .and_then(|mistakes| {
                let table = missed::Table {
                    id: "typing-timeline-missed",
                    title: "editor.typingTest.results.mistakesLabel",
                    height: MISSED_HEIGHT,
                    framed: false,
                    scroll: &self.missed_scroll,
                };
                missed::table(table, mistakes, &self.missed, cx)
            })
            .map(|table| {
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .rounded(RADIUS_MD)
                    .border_rem(1.)
                    .border_color(palette.edge)
                    .bg(palette.surface)
                    .p(space(3.))
                    .child(table)
            });
        let warning = self.model.char_correlation_unavailable().then(|| {
            div()
                .id("typing-timeline-correlation")
                .flex_shrink_0()
                .text_size(TEXT_2XS)
                .line_height(LINE_XS)
                .text_color(palette.warning)
                .child(cx.t("editor.typingTest.history.timeline.correlationUnreliable"))
                .test_support()
        });
        let bubble = self.tip.as_ref().map(|shown| tip::bubble(shown, cx));
        div()
            .id("typing-timeline-panel")
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_h_0()
            .gap(space(3.))
            .children(warning)
            .child(self.cards(cx))
            .child(timeline)
            .children(missed_box)
            .children(bubble)
            .test_support()
    }
}
