// SPDX-License-Identifier: GPL-2.0-or-later
//! The rows of a timeline: each draws its keystrokes and pauses on the run's
//! shared axis, and says what is under the pointer.

use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Context, FontWeight, Hsla, IntoElement,
    MouseMoveEvent, ParentElement as _, Pixels, Rgba, ScrollHandle, SharedString, Styled as _, TextAlign,
    TextRun, Window, canvas, div, point, px, quad, size,
};
use pipette_i18n::Args;
use pipette_stats::EMPTY_STAT_VALUE;
use pipette_stats::format::{fmt_ms, format_percent_label};
use pipette_stats::wpm::format_wpm;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::timeline::{
    KeystrokeSegment, LineTimelineLine, TimelineFillKind, TimelineModel, WordTimelineSegment,
    WordTimelineWord,
};

use super::super::tip::{OnTip, Tip};
use super::TimelinePanel;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, RADIUS, REM_PX, TEXT_2XS, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, ColorScheme, color::with_alpha};

/// The height of a lane of bars, and the gap around each bar.
const LANE: f32 = 18.;
const BAR_INSET: f32 = 2.;
/// The narrowest bar that shows its character.
const LABEL_MIN: f32 = 12.;
const LABEL_FONT: f32 = 10.;

/// The colour of a bar or marker.
pub(super) fn fill(kind: TimelineFillKind, cx: &App) -> Rgba {
    let palette = cx.palette();
    match kind {
        TimelineFillKind::Normal => palette.accent,
        TimelineFillKind::Mistake => palette.danger,
        TimelineFillKind::Overlap => palette.warning,
        TimelineFillKind::Unjudged | TimelineFillKind::Blank => palette.content_muted,
        TimelineFillKind::LeadIn => palette.edge_strong,
    }
}

/// The colour of the character on a bar.
fn label_color(kind: TimelineFillKind, cx: &App) -> Rgba {
    let palette = cx.palette();
    // The warning fill is light enough to need dark text in either theme.
    let overlap =
        if cx.color_scheme() == ColorScheme::Dark { palette.content_inverse } else { palette.content };
    match kind {
        TimelineFillKind::Overlap => overlap,
        TimelineFillKind::Unjudged => palette.content,
        _ => palette.content_inverse,
    }
}

/// The bubble over a keystroke bar.
fn keystroke_text(header: &str, seg: &KeystrokeSegment, cx: &App) -> String {
    let t = |key: &str| cx.t(&format!("editor.typingTest.history.timeline.{key}"));
    let offset = Args::new().with("ms", seg.true_start_ms.round());
    let correct = match seg.correct {
        Some(true) => "tooltip.correct",
        Some(false) => "tooltip.mistake",
        None => "tooltip.unjudged",
    };
    let overlap = match seg.overlapped {
        Some(true) => "tooltip.overlapYes",
        Some(false) => "tooltip.overlapNo",
        None => "tooltip.overlapUnknown",
    };
    let duration = if seg.open_ended {
        t("tooltip.releaseUnobserved").to_string()
    } else {
        fmt_ms(Some(seg.end_ms - seg.start_ms))
    };
    let label = seg.label.to_string_lossy();
    let label = if label.is_empty() { EMPTY_STAT_VALUE.into() } else { label };
    format!(
        "{header} · {}\n{label}: {duration}\n{}: {}\n{}: {}",
        cx.t_args("editor.typingTest.history.timeline.tooltip.offset", &offset),
        t("stats.accuracy"),
        t(correct),
        t("stats.overlap"),
        t(overlap),
    )
}

/// The bubble over a pause.
fn pause_text(lead_in: bool, lines: bool, duration_ms: f64, cx: &App) -> String {
    let key = |name: &str| format!("editor.typingTest.history.timeline.{name}");
    let (label, value) = match (lead_in, lines) {
        (false, false) => ("legend.blank", "tooltip.blankDuration"),
        (false, true) => ("legend.blankLine", "tooltip.blankDuration"),
        (true, false) => ("legend.leadIn", "tooltip.leadInDuration"),
        (true, true) => ("legend.leadInLine", "tooltip.leadInLineDuration"),
    };
    let ms = Args::new().with("ms", duration_ms.round());
    format!("{}: {}", cx.t(&key(label)), cx.t_args(&key(value), &ms))
}

/// One row's drawing.
struct Strip {
    segments: Vec<WordTimelineSegment>,
    /// Where each word but the first starts, in line rows.
    separators: Vec<f64>,
    lanes: usize,
    max_ms: f64,
    lines: bool,
    /// What the bubble of a keystroke starts with.
    header: String,
}

impl Strip {
    fn height(&self) -> f32 {
        self.lanes.max(1) as f32 * LANE
    }

    /// The box of a segment within `bounds`.
    fn rect(&self, segment: &WordTimelineSegment, bounds: Bounds<Pixels>, zoom: f32) -> Bounds<Pixels> {
        let across = |ms: f64| bounds.size.width * (ms / self.max_ms.max(1.)) as f32;
        let (start, end, top, height) = match segment {
            WordTimelineSegment::Keystroke(k) => {
                (k.start_ms, k.end_ms, k.lane as f32 * LANE + BAR_INSET, LANE - BAR_INSET * 2.)
            }
            WordTimelineSegment::Blank(b) | WordTimelineSegment::LeadInPause(b) => {
                (b.start_ms, b.end_ms, 0., self.height())
            }
        };
        Bounds::new(
            bounds.origin + point(across(start), px(top * zoom)),
            size(across(end - start).max(px(1.)), px(height * zoom)),
        )
    }

    fn paint(&self, bounds: Bounds<Pixels>, zoom: f32, window: &mut Window, cx: &mut App) {
        // A row outside what is shown costs nothing.
        if !window.content_mask().bounds.intersects(&bounds) {
            return;
        }
        let mask = window.content_mask().bounds;
        for segment in &self.segments {
            let rect = self.rect(segment, bounds, zoom);
            if rect.right() < mask.left() || rect.left() > mask.right() {
                continue;
            }
            let (kind, color) = match segment {
                WordTimelineSegment::Keystroke(k) => {
                    let kind = TimelineFillKind::of(k);
                    (Some((kind, k)), fill(kind, cx))
                }
                WordTimelineSegment::Blank(_) => (None, with_alpha(fill(TimelineFillKind::Blank, cx), 0.18)),
                WordTimelineSegment::LeadInPause(_) => {
                    (None, with_alpha(fill(TimelineFillKind::LeadIn, cx), 0.28))
                }
            };
            window.paint_quad(quad(rect, px(0.), color, px(0.), color, BorderStyle::default()));
            // Characters are drawn on the bars of line rows only.
            let Some((kind, k)) = kind.filter(|_| self.lines) else { continue };
            if rect.size.width >= px(LABEL_MIN * zoom) {
                label(k, rect, label_color(kind, cx), zoom, window, cx);
            }
        }
        let separator = cx.palette().edge_subtle;
        for &start in &self.separators {
            let x = bounds.size.width * (start / self.max_ms.max(1.)) as f32 - px(0.5 * zoom);
            let at = bounds.origin + point(x.max(px(0.)), px(0.));
            let rect = Bounds::new(at, size(px(zoom), bounds.size.height));
            window.paint_quad(quad(rect, px(0.), separator, px(0.), separator, BorderStyle::default()));
        }
    }

    /// What the pointer at `at` is over.
    fn under(
        &self,
        at: gpui_kit::Point<Pixels>,
        bounds: Bounds<Pixels>,
        zoom: f32,
        cx: &App,
    ) -> Option<String> {
        // The last drawn is on top.
        let segment = self.segments.iter().rev().find(|s| self.rect(s, bounds, zoom).contains(&at))?;
        Some(match segment {
            WordTimelineSegment::Keystroke(k) => keystroke_text(&self.header, k, cx),
            WordTimelineSegment::Blank(b) => pause_text(false, self.lines, b.true_duration_ms, cx),
            WordTimelineSegment::LeadInPause(b) => pause_text(true, self.lines, b.true_duration_ms, cx),
        })
    }
}

fn label(
    k: &KeystrokeSegment,
    rect: Bounds<Pixels>,
    color: Rgba,
    zoom: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let text = k.label.to_string_lossy();
    if text.is_empty() {
        return;
    }
    let size = px(LABEL_FONT * zoom);
    let mut font = window.text_style().font();
    font.weight = FontWeight::SEMIBOLD;
    let run = TextRun {
        len: text.len(),
        font,
        color: Hsla::from(color),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(text.into(), size, &[run], None);
    window.with_content_mask(Some(ContentMask { bounds: rect }), |window| {
        if let Err(err) = line.paint(rect.origin, size, TextAlign::Left, None, window, cx) {
            log::warn!("[typing-test] a keystroke label could not be drawn: {err}");
        }
    });
}

/// The bars of a row, `width` wide.
fn strip(source: usize, strip: Strip, width: Pixels, tip: OnTip, window: &Window) -> AnyElement {
    let zoom = window.rem_size().as_f32() / REM_PX;
    let height = rem(strip.height());
    let strip = Rc::new(strip);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            strip.paint(bounds, zoom, window, cx);
            let drawn = Rc::clone(&strip);
            let tip = Rc::clone(&tip);
            let mask = window.content_mask().bounds;
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if !phase.bubble() {
                    return;
                }
                let at = event.position;
                let over = bounds.contains(&at) && mask.contains(&at);
                let text = over.then(|| drawn.under(at, bounds, zoom, cx)).flatten();
                tip(source, text.map(|text| Tip { source, text: text.into(), at }), cx);
            });
        },
    )
    .w(width)
    .h(height)
    .flex_shrink_0()
    .into_any_element()
}

/// `parts` joined, with the label of each before its value.
fn stat_line(parts: &[(&str, String)], cx: &App) -> String {
    let parts = parts.iter().map(|(key, value)| {
        format!("{} {value}", cx.t(&format!("editor.typingTest.history.timeline.stats.{key}")))
    });
    parts.collect::<Vec<_>>().join(" · ")
}

fn or_dash(text: String) -> SharedString {
    if text.is_empty() { EMPTY_STAT_VALUE.into() } else { text.into() }
}

fn joined<'a>(words: impl Iterator<Item = &'a pipette_typing_test::JsString>) -> String {
    words.map(|word| word.to_string_lossy()).collect::<Vec<_>>().join(" ")
}

/// The axis the line rows share and what of it is shown.
#[derive(Clone, Copy)]
struct Axis {
    max_ms: f64,
    width: Pixels,
    viewport: Pixels,
    scrolled: Pixels,
}

/// The row of a line: its header stays at what is shown while the bars move.
fn line_row(
    line: &LineTimelineLine,
    romaji: bool,
    axis: Axis,
    tip: OnTip,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let Axis { max_ms, width, viewport, scrolled } = axis;
    let palette = cx.palette();
    let mono = cx.theme().mono_font_family.clone();
    let text = joined(line.words.iter().map(|w| &w.display));
    let stats = &line.stats;
    let mut parts: Vec<(&str, String)> = Vec::new();
    if let Some(kpm) = stats.kpm {
        parts.push(("kpm", kpm.round().to_string()));
    }
    if let Some(accuracy) = stats.accuracy {
        parts.push(("accuracy", format_percent_label(Some(accuracy / 100.))));
    }
    if let Some(overlap) = stats.overlap_rate {
        parts.push(("overlap", format_percent_label(Some(overlap))));
    }
    let seconds = Args::new().with("s", format!("{:.1}", stats.duration_seconds));
    let duration = cx.t_args("editor.typingTest.history.timeline.stats.durationSeconds", &seconds);
    let mut summary = stat_line(&parts, cx);
    if !summary.is_empty() {
        summary.push_str(" · ");
    }
    summary.push_str(&duration);

    let badge = div()
        .flex_shrink_0()
        .rounded_full()
        .bg(palette.surface_dim)
        .px(space(1.5))
        .text_size(TEXT_2XS)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.content_secondary)
        .child((line.line_index + 1).to_string());
    let header = div()
        .flex()
        .flex_col()
        .gap(space(0.5))
        .relative()
        .left(scrolled)
        .w(viewport)
        .bg(palette.surface)
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(space(2.))
                .child(badge)
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_family(mono.clone())
                        .text_size(TEXT_XS)
                        .line_height(LINE_XS)
                        .text_color(palette.content)
                        .child(or_dash(text.clone())),
                )
                .child(
                    div()
                        .ml_auto()
                        .flex_shrink_0()
                        .text_size(TEXT_2XS)
                        .text_color(palette.content_muted)
                        .child(summary),
                ),
        )
        .children(romaji.then(|| {
            div()
                .truncate()
                .font_family(mono)
                .text_size(TEXT_2XS)
                .text_color(palette.content_muted)
                .child(or_dash(joined(line.words.iter().map(|w| &w.typed))))
        }));
    let bars = Strip {
        segments: line.segments.clone(),
        separators: line.words.iter().skip(1).map(|w| w.start_ms).collect(),
        lanes: line.lane_count,
        max_ms,
        lines: true,
        header: text,
    };
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(space(0.5))
        .w(width)
        .child(header)
        .child(strip(line.line_index, bars, width, tip, window))
        .into_any_element()
}

fn word_row(
    word: &WordTimelineWord,
    max_ms: f64,
    width: Pixels,
    tip: OnTip,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let palette = cx.palette();
    let text = word.display.to_string_lossy().into_owned();
    let stats = &word.stats;
    let mut parts: Vec<(&str, String)> = Vec::new();
    if let Some(pace) = stats.word_pace {
        parts.push(("wordPace", format_wpm(pace)));
    }
    if let Some(accuracy) = stats.accuracy {
        parts.push(("accuracy", format_percent_label(Some(accuracy / 100.))));
    }
    if let Some(overlap) = stats.overlap_rate {
        parts.push(("overlap", format_percent_label(Some(overlap))));
    }
    parts.push(("duration", fmt_ms(Some(stats.duration_ms))));
    let header = div()
        .flex()
        .items_baseline()
        .gap(space(2.))
        .child(
            div()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content)
                .child(or_dash(text.clone())),
        )
        .children(word.partial.then(|| {
            div()
                .rounded(RADIUS)
                .bg(with_alpha(palette.warning, 0.2))
                .px(space(1.))
                .text_size(TEXT_2XS)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.warning)
                .child(cx.t("editor.typingTest.history.timeline.partialBadge"))
        }))
        .child(div().text_size(TEXT_2XS).text_color(palette.content_muted).child(stat_line(&parts, cx)));
    let bars = Strip {
        segments: word.segments.clone(),
        separators: Vec::new(),
        lanes: word.lane_count,
        max_ms,
        lines: false,
        header: text,
    };
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(space(0.5))
        .w(width)
        .child(header)
        .child(strip(word.index, bars, width, tip, window))
        .into_any_element()
}

/// Every row, per line for a run with lines, else per word.
pub(super) fn rows(
    model: &TimelineModel,
    log: &RunKeystrokeLog,
    width: Pixels,
    scroll: &ScrollHandle,
    tip: OnTip,
    window: &Window,
    cx: &Context<TimelinePanel>,
) -> gpui_kit::Div {
    let column = div().flex().flex_col().gap(space(2.)).w(width);
    match &model.line_model {
        Some(lines) => {
            let zoom = window.rem_size().as_f32() / REM_PX;
            let viewport = (scroll.bounds().size.width - px(16. * zoom)).max(px(0.)).min(width);
            let viewport = if viewport > px(0.) { viewport } else { width };
            let scrolled = -scroll.offset().x;
            let romaji = log.romaji_input == Some(true);
            let axis = Axis { max_ms: lines.max_display_ms, width, viewport, scrolled };
            column.children(
                lines.lines.iter().map(|line| line_row(line, romaji, axis, Rc::clone(&tip), window, cx)),
            )
        }
        None => {
            column.children(model.word_model.words.iter().map(|word| {
                word_row(word, model.word_model.max_display_ms, width, Rc::clone(&tip), window, cx)
            }))
        }
    }
}
