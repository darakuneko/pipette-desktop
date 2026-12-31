// SPDX-License-Identifier: GPL-2.0-or-later
//! The missed characters as bars (MissedTable in mistake-summary.tsx), for a
//! run's timeline and the history's ranking.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, prelude::*,
};
use pipette_i18n::Args;
use pipette_js_json::Object;
use pipette_stats::EMPTY_STAT_VALUE;
use pipette_typing_test::missed::{
    MissedCharDetail, MissedDetails, bar_fill_split, sorted_mistake_entries, typed_instead,
};

use crate::components::{RemStyled as _, Tooltip};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, RADIUS, RADIUS_MD, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// The widths of the word, typed and count columns.
const WORD: f32 = 72.;
const TYPED: f32 = 80.;
const COUNT: f32 = 48.;

/// The number of characters a count stands for.
fn count_of(value: f64) -> u64 {
    value.max(0.) as u64
}

/// What was typed for a mistake, with its counts or without.
fn typed(detail: Option<&MissedCharDetail>, counts: bool) -> Option<String> {
    let entries = typed_instead(detail?);
    if entries.is_empty() {
        return None;
    }
    let shown = entries.iter().map(|(c, n)| {
        let c = c.to_string_lossy();
        if counts { format!("{c}: {n}") } else { c.into_owned() }
    });
    Some(shown.collect::<Vec<_>>().join(", "))
}

/// What a bar says on hover.
fn bar_text(count: f64, detail: Option<&MissedCharDetail>, cx: &App) -> SharedString {
    let Some(detail) = detail else { return cx.t("editor.typingTest.results.missedBarNoDetail") };
    let mut lines = Vec::new();
    if let Some(chars) = typed(Some(detail), true) {
        let args = Args::new().with("chars", chars);
        lines.push(cx.t_args("editor.typingTest.results.missedBarTypedLine", &args).to_string());
    }
    let moved_on = detail.moved_on_count.clamp(0., count);
    let line = |key: &str, n: f64| cx.t_args(key, &Args::new().with("count", count_of(n))).to_string();
    lines.push(line("editor.typingTest.results.missedBarCorrectedLine", count - moved_on));
    lines.push(line("editor.typingTest.results.missedBarMovedOnLine", moved_on));
    lines.join("\n").into()
}

/// Where and how a table is shown.
pub(super) struct Table<'a> {
    pub id: &'static str,
    /// The i18n key of the heading.
    pub title: &'static str,
    /// What bounds the rows before they scroll, in design pixels.
    pub height: f32,
    /// Whether the rows have a border of their own.
    pub framed: bool,
    pub scroll: &'a ScrollHandle,
}

/// The table of `mistakes`, most first; `None` without any.
pub(super) fn table(
    shown: Table<'_>,
    mistakes: &Object,
    details: &MissedDetails,
    cx: &App,
) -> Option<AnyElement> {
    let Table { id, title, height, framed, scroll } = shown;
    let entries = sorted_mistake_entries(mistakes);
    let most = entries.first()?.1;
    let palette = cx.palette();
    let mono = cx.theme().mono_font_family.clone();
    let rows = entries.into_iter().enumerate().map(|(at, (key, count))| {
        let detail = details.get(&key);
        let typed =
            typed(detail, false).map_or_else(|| EMPTY_STAT_VALUE.to_owned(), |chars| format!("→ {chars}"));
        let fill = if most > 0. { count / most } else { 0. };
        let (moved_on, corrected) = bar_fill_split(count, detail);
        let part = |percent: f64, color: gpui_kit::Rgba| {
            div().h_full().w(gpui_kit::relative((percent / 100.) as f32)).bg(color)
        };
        let bar = div()
            .id((id, at))
            .h(rem(6.))
            .w_full()
            .rounded(RADIUS)
            .overflow_hidden()
            .bg(palette.surface_dim)
            .child(
                div()
                    .flex()
                    .h_full()
                    .w(gpui_kit::relative(fill as f32))
                    .child(part(moved_on, palette.danger))
                    .child(part(corrected, palette.content_muted)),
            );
        let tip = bar_text(count, detail, cx);
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(space(2.))
            .child(
                div()
                    .w(rem(WORD))
                    .truncate()
                    .font_family(mono.clone())
                    .child(key.to_string_lossy().into_owned()),
            )
            .child(div().w(rem(TYPED)).truncate().text_color(palette.content_muted).child(typed))
            .child(
                div().flex_1().min_w_0().child(Tooltip::new((SharedString::from(id), at), tip, bar).w_full()),
            )
            .child(div().w(rem(COUNT)).flex().justify_end().child(count.to_string()))
    });
    let body = div()
        .id(id)
        .flex()
        .flex_col()
        .gap(space(1.))
        .max_h(rem(height))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .p(space(2.))
        .bg(palette.surface)
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .text_color(palette.content)
        .when(framed, |body| body.rounded(RADIUS_MD).border_rem(1.).border_color(palette.edge))
        .children(rows)
        .test_support();
    Some(
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .gap(space(2.))
            .child(heading(title, cx))
            .child(body)
            .into_any_element(),
    )
}

/// The heading of a section of the history or the timeline.
pub(super) fn heading(key: &str, cx: &App) -> gpui_kit::Div {
    div()
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(cx.palette().content_muted)
        .child(SharedString::from(cx.t(key).to_uppercase()))
}
