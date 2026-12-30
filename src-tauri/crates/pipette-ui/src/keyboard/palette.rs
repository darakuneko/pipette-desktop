// SPDX-License-Identifier: GPL-2.0-or-later
//! The wide-hue ramp of src/renderer/utils/chart-palette.ts, shared by the
//! keyboard heatmap and the chart series: hue 220 (blue) to 0 (red), with a
//! lightness band per theme.

use gpui_kit::Rgba;

use crate::theme::ColorScheme;
use crate::theme::color::parse_css_color;

/// Below this value, after the square root curve, a cell is not painted.
pub const PALETTE_MIN_T: f64 = 0.05;
/// The fifth series colour of the interval chart, which the ramp lacks.
pub const CHART_CYAN_SERIES_COLOR: u32 = 0x06b6d4;

const HUE_START: f64 = 220.;
const HUE_RANGE: f64 = 220.;
const SAT_LIGHT: f64 = 60.;
const SAT_DARK: f64 = 65.;
const L_LIGHT_START: f64 = 72.;
const L_LIGHT_RANGE: f64 = 22.;
const L_DARK_START: f64 = 65.;
const L_DARK_RANGE: f64 = 15.;

/// An `hsl()` colour: the hue in degrees, the others in percent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsl {
    pub hue: f64,
    pub saturation: f64,
    pub lightness: f64,
}

impl Hsl {
    /// The CSS notation.
    pub fn css(self) -> String {
        format!("hsl({}, {}%, {}%)", self.hue, self.saturation, self.lightness)
    }

    pub fn to_rgba(self) -> Rgba {
        let hue = self.hue.rem_euclid(360.);
        let saturation = (self.saturation / 100.).clamp(0., 1.);
        let lightness = (self.lightness / 100.).clamp(0., 1.);
        let chroma = saturation * lightness.min(1. - lightness);
        let channel = |offset: f64| {
            let k = (offset + hue / 30.) % 12.;
            (lightness - chroma * (k - 3.).min(9. - k).clamp(-1., 1.)) as f32
        };
        Rgba { r: channel(0.), g: channel(8.), b: channel(4.), a: 1. }
    }

    /// Reads `hsl(h, s%, l%)`.
    pub fn parse(value: &str) -> Option<Self> {
        let inner = value.strip_prefix("hsl(")?.strip_suffix(')')?;
        let mut parts = inner.split(',').map(|part| part.trim().trim_end_matches('%').parse::<f64>().ok());
        let hsl = Self { hue: parts.next()??, saturation: parts.next()??, lightness: parts.next()?? };
        (parts.next().is_none() && parse_css_color(value).is_some()).then_some(hsl)
    }
}

/// `Math.round`: halves go up.
fn round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 { floor + 1. } else { floor }
}

/// The colour at `t` of the ramp, 0 to 1.
fn ramp(t: f64, scheme: ColorScheme) -> Hsl {
    let (saturation, start, range) = match scheme {
        ColorScheme::Light => (SAT_LIGHT, L_LIGHT_START, L_LIGHT_RANGE),
        ColorScheme::Dark => (SAT_DARK, L_DARK_START, L_DARK_RANGE),
    };
    Hsl {
        hue: round(HUE_START - HUE_RANGE * t),
        saturation,
        lightness: round((start - range * t) * 10.) / 10.,
    }
}

/// The fill of a 0 to 1 intensity, `None` below the visibility floor. The
/// square root keeps rare keys visible.
pub fn palette_color_from_intensity(intensity: f64, scheme: ColorScheme) -> Option<Hsl> {
    if !intensity.is_finite() {
        return None;
    }
    let t = intensity.clamp(0., 1.).sqrt();
    (t >= PALETTE_MIN_T).then(|| ramp(t, scheme))
}

/// The colour of series `index` of `total`, evenly spread over the ramp.
pub fn chart_series_color(index: f64, total: f64, scheme: ColorScheme) -> Hsl {
    if !index.is_finite() || !total.is_finite() || total <= 0. {
        return ramp(0., scheme);
    }
    // Not `clamp`: a total below 1 puts the upper bound under the lower one.
    let index = index.floor().max(0.).min(total - 1.);
    let t = if total == 1. { 0. } else { index / (total - 1.) };
    ramp(t, scheme)
}
