// SPDX-License-Identifier: GPL-2.0-or-later
//! The charts: line, bar and stacked bar charts on linear, log and category
//! axes, the heat grid, the legend and the hover tooltip.
//!
//! A chart's data ([`ChartData`], [`HeatGridData`]) is built once, off the
//! window's thread; drawing only reads it. A pointer move finds the row under
//! the pointer and hands its tooltip to the [`ChartTip`], a view of its own,
//! so that a chart is not drawn again for it.

mod data;
mod hbar;
mod heat;
mod paint;
mod pie;
mod tip;
mod view;

pub use data::{
    Bar, Category, ChartData, Ground, MARGIN_BOTTOM, MARGIN_LEFT, MARGIN_RIGHT, MARGIN_TOP, Plot, RIGHT_AXIS,
    Reference, Series, SeriesKind, Side, TooltipFor, XAxis, YAxis,
};
pub use hbar::{HBar, HBarData, hbar};
pub use heat::{HeatCell, HeatGridData, HeatHeight, HeatShape, heat_grid};
pub use pie::{PieData, PieSlice, pie};
pub use tip::{ChartTip, Hover};
pub use view::{LegendToggle, chart};

use gpui_kit::{App, Rgba, hsla};
use pipette_analyze::color::{Color, Theme, Token};

use crate::theme::{ActivePalette as _, ColorScheme};

/// The colour of the theme `color` names.
pub fn resolve(color: Color, cx: &App) -> Rgba {
    match color {
        Color::Token(token) => {
            let palette = cx.palette();
            match token {
                Token::Accent => palette.accent,
                Token::AccentHover => palette.accent_hover,
                Token::Danger => palette.danger,
                Token::Success => palette.success,
                Token::Warning => palette.warning,
                Token::Content => palette.content,
                Token::ContentMuted => palette.content_muted,
                Token::ContentSecondary => palette.content_secondary,
                Token::Surface => palette.surface,
                Token::SurfaceDim => palette.surface_dim,
                Token::Edge => palette.edge,
            }
        }
        Color::Hsl(c) => hsla((c.h / 360.) as f32, (c.s / 100.) as f32, (c.l / 100.) as f32, 1.).into(),
        Color::Rgba(c) => Rgba {
            r: f32::from(c.r) / 255.,
            g: f32::from(c.g) / 255.,
            b: f32::from(c.b) / 255.,
            a: c.a as f32,
        },
    }
}

/// The theme the ramps of the calculations are asked for.
pub fn color_theme(cx: &App) -> Theme {
    match cx.color_scheme() {
        ColorScheme::Light => Theme::Light,
        ColorScheme::Dark => Theme::Dark,
    }
}
