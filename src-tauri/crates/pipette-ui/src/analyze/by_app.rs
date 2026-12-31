// SPDX-License-Identifier: GPL-2.0-or-later
//! The By App tab: each app's share of the keystrokes, and its speed.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div,
};
use pipette_analyze::by_app::{app_usage_slices, wpm_by_app_bars};
use pipette_analyze::chart::Axis;
use pipette_analyze::color::{Color, Token};
use pipette_stats::wpm::format_wpm;

use super::chart::{HBar, HBarData, PieData, PieSlice, hbar, pie};
use super::model::{Format, Input};
use super::pane::{PaneView, message};
use crate::components::RemStyled as _;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, TEXT_SM, space};
use crate::theme::ActivePalette as _;

/// The height of each of the two charts.
const HEIGHT: f32 = 256.;

/// One of the two charts, each read on its own.
pub enum Part<T> {
    Loading,
    Empty,
    Shown(Arc<T>),
}

pub struct ByAppModel {
    /// Empty without a keystroke.
    pub usage: Part<PieData>,
    /// Empty without an app with typing time.
    pub speeds: Part<HBarData>,
}

fn part<T>(read: bool, shown: Option<Arc<T>>) -> Part<T> {
    match (read, shown) {
        (false, _) => Part::Loading,
        (true, None) => Part::Empty,
        (true, Some(data)) => Part::Shown(data),
    }
}

pub fn build(input: &Input, format: &Format) -> ByAppModel {
    let Format { catalog, locale, .. } = format;
    let slices = app_usage_slices(catalog, *locale, input.theme, input.rows.usage());
    let usage = (!slices.is_empty()).then(|| {
        let slices = slices
            .into_iter()
            .map(|s| PieSlice { name: s.name.into(), value: s.value, color: s.color, tooltip: s.tooltip })
            .collect();
        Arc::new(PieData { slices })
    });
    let bars = wpm_by_app_bars(catalog, *locale, input.rows.wpm_by_app());
    let speeds = (!bars.is_empty()).then(|| {
        let axis = Axis::from_zero(bars.iter().map(|b| b.wpm), true).unwrap_or_else(|| Axis::fixed(0., 1.));
        let ticks = axis.ticks.iter().map(|&v| format_wpm(v).into()).collect();
        let color = Color::Token(Token::Accent);
        Arc::new(HBarData {
            names: bars.iter().map(|b| SharedString::from(b.name.clone())).collect(),
            bars: bars.iter().map(|b| vec![HBar { from: 0., to: b.wpm, color }]).collect(),
            axis,
            ticks,
            tooltips: bars.into_iter().map(|b| b.tooltip).collect(),
            names_width: 160.,
            font: 14.,
            ends: Vec::new(),
            row_lines: true,
        })
    });
    ByAppModel {
        usage: part(input.rows.usage.is_some(), usage),
        speeds: part(input.rows.wpm_by_app.is_some(), speeds),
    }
}

impl PaneView {
    pub(super) fn by_app(&self, model: &ByAppModel, cx: &mut Context<Self>) -> AnyElement {
        let section = |title: &str, cx: &Context<Self>| {
            let title = div()
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.palette().content)
                .child(cx.t(title));
            div().flex().flex_col().flex_shrink_0().gap(space(2.)).child(title)
        };
        let empty = |id, key: &str, cx: &Context<Self>| {
            let palette = cx.palette();
            div()
                .rounded(crate::metrics::RADIUS)
                .border_rem(1.)
                .border_color(palette.edge)
                .bg(palette.surface_alt)
                .child(message(id, cx.t(key), cx))
                .into_any_element()
        };
        let loading = |id, key: &str, cx: &Context<Self>| message(id, cx.t(key), cx);
        let usage = match &model.usage {
            Part::Loading => loading("analyze-app-usage-loading", "analyze.appUsage.loading", cx),
            Part::Empty => empty("analyze-app-usage-empty", "analyze.appUsage.empty", cx),
            Part::Shown(data) => section("analyze.appUsage.title", cx)
                .child(pie("analyze-app-usage".into(), data, HEIGHT, &self.tip, cx))
                .into_any_element(),
        };
        let speeds = match &model.speeds {
            Part::Loading => loading("analyze-wpm-by-app-loading", "analyze.wpmByApp.loading", cx),
            Part::Empty => empty("analyze-wpm-by-app-empty", "analyze.wpmByApp.empty", cx),
            Part::Shown(data) => section("analyze.wpmByApp.title", cx)
                .child(hbar("analyze-wpm-by-app".into(), data, HEIGHT, &self.tip))
                .into_any_element(),
        };
        div().flex().flex_col().gap(space(6.)).child(usage).child(speeds).into_any_element()
    }
}
