// SPDX-License-Identifier: GPL-2.0-or-later
//! Chart colours as theme token names or numbers, and the wide-hue ramp of
//! the heatmap and the chart series (hue 220° cool to 0° warm).

use pipette_layout::ergonomics::{FINGER_LIST, FingerType};
use pipette_stats::js;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Theme {
    Light,
    Dark,
}

/// A colour of the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Token {
    Accent,
    AccentHover,
    Danger,
    Success,
    Warning,
    Content,
    ContentMuted,
    ContentSecondary,
    Surface,
    SurfaceDim,
    Edge,
}

impl Token {
    /// The token's name in the theme (`--color-<name>`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Accent => "accent",
            Self::AccentHover => "accent-hover",
            Self::Danger => "danger",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Content => "content",
            Self::ContentMuted => "content-muted",
            Self::ContentSecondary => "content-secondary",
            Self::Surface => "surface",
            Self::SurfaceDim => "surface-dim",
            Self::Edge => "edge",
        }
    }
}

/// Hue in degrees, saturation and lightness in percent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Hsl {
    pub h: f64,
    pub s: f64,
    pub l: f64,
}

/// Red, green and blue (0 to 255) with an alpha of 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum Color {
    Token(Token),
    Hsl(Hsl),
    Rgba(Rgba),
}

/// The fifth series of the interval chart, a cyan the ramp does not give.
pub const CHART_CYAN_SERIES_COLOR: Rgba = Rgba { r: 0x06, g: 0xb6, b: 0xd4, a: 1.0 };

/// Below this transformed intensity a cell is not painted.
pub const PALETTE_MIN_T: f64 = 0.05;

pub const CHART_TICK_FONT_SIZE: f32 = 11.0;
pub const CHART_LEGEND_FONT_SIZE: f32 = 12.0;

fn hsl_from_ramp(t: f64, theme: Theme) -> Hsl {
    let h = js::round(220.0 - 220.0 * t);
    let (s, l) = match theme {
        Theme::Light => (60.0, 72.0 - 22.0 * t),
        Theme::Dark => (65.0, 65.0 - 15.0 * t),
    };
    Hsl { h, s, l: js::round(l * 10.0) / 10.0 }
}

/// The fill of a heatmap cell of intensity 0 to 1, `None` below the floor. A
/// square root keeps rare keys visible.
pub fn palette_color_from_intensity(intensity: f64, theme: Theme) -> Option<Hsl> {
    if !intensity.is_finite() {
        return None;
    }
    let t = intensity.clamp(0.0, 1.0).sqrt();
    (t >= PALETTE_MIN_T).then(|| hsl_from_ramp(t, theme))
}

/// The colour of series `index` of `total`, spread evenly over the ramp.
pub fn chart_series_color(index: f64, total: f64, theme: Theme) -> Hsl {
    if !index.is_finite() || !total.is_finite() || total <= 0.0 {
        return hsl_from_ramp(0.0, theme);
    }
    let clamped = js::min(js::max(0.0, index.floor()), total - 1.0);
    let t = if total == 1.0 { 0.0 } else { clamped / (total - 1.0) };
    hsl_from_ramp(t, theme)
}

/// Left and right share a colour per finger role: thumb, index, middle, ring,
/// pinky from cool to warm.
pub fn finger_color(finger: FingerType, theme: Theme) -> Hsl {
    let role = match finger {
        FingerType::LeftThumb | FingerType::RightThumb => 0.0,
        FingerType::LeftIndex | FingerType::RightIndex => 1.0,
        FingerType::LeftMiddle | FingerType::RightMiddle => 2.0,
        FingerType::LeftRing | FingerType::RightRing => 3.0,
        FingerType::LeftPinky | FingerType::RightPinky => 4.0,
    };
    chart_series_color(role, 5.0, theme)
}

pub fn finger_colors(theme: Theme) -> [(FingerType, Hsl); 10] {
    FINGER_LIST.map(|finger| (finger, finger_color(finger, theme)))
}
