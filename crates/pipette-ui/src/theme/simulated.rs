// SPDX-License-Identifier: GPL-2.0-or-later
//! The complement colour a theme pack gets for `key-label-simulated` and
//! `wire-col` when it names none: the source hue turned by 180 degrees, with
//! the lightness clamped for the pack's scheme
//! (src/renderer/utils/simulated-color.ts).

use gpui_kit::Rgba;

use super::ColorScheme;
use super::color::{hex, parse_css_color};

/// Below this saturation (percent) a colour has no hue to turn.
const ACHROMATIC_SATURATION: f64 = 10.;
const LIGHT_MAX_LIGHTNESS: f64 = 50.;
const DARK_MIN_LIGHTNESS: f64 = 60.;

struct Hsl {
    h: f64,
    s: f64,
    l: f64,
}

/// The complement of the CSS colour `source`, or `fallback` when `source` is
/// unreadable or grey.
pub fn derive_complement(source: &str, scheme: ColorScheme, fallback: Rgba) -> Rgba {
    let Some(hsl) = parse(source).filter(|hsl| hsl.s >= ACHROMATIC_SATURATION) else {
        return fallback;
    };
    let lightness = match scheme {
        ColorScheme::Light => hsl.l.min(LIGHT_MAX_LIGHTNESS),
        ColorScheme::Dark => hsl.l.max(DARK_MIN_LIGHTNESS),
    };
    to_rgb(&Hsl { h: (hsl.h + 180.) % 360., s: hsl.s, l: lightness })
}

fn parse(value: &str) -> Option<Hsl> {
    let value = value.trim();
    // An hsl() source is read as written, without a round trip through RGB.
    let lower = value.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("hsl(").or_else(|| lower.strip_prefix("hsla(")) {
        parse_css_color(value)?;
        let mut parts = inner
            .trim_end_matches(')')
            .split('/')
            .next()?
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|part| !part.is_empty());
        let hue = parts.next()?;
        let h = [("deg", 1.), ("grad", 0.9), ("rad", 180. / std::f64::consts::PI), ("turn", 360.)]
            .iter()
            .find_map(|(unit, factor)| Some(hue.strip_suffix(unit)?.parse::<f64>().ok()? * factor))
            .or_else(|| hue.parse().ok())?;
        let s = parts.next()?.trim_end_matches('%').parse().ok()?;
        let l = parts.next()?.trim_end_matches('%').parse().ok()?;
        return Some(Hsl { h: h.rem_euclid(360.), s, l });
    }
    // In f64, as the renderer computes it: a byte of a hex colour is exact,
    // and a percentage is not rounded to a byte.
    let color = parse_css_color(value)?;
    let channels = match lower.strip_prefix("rgb(").or_else(|| lower.strip_prefix("rgba(")) {
        Some(inner) => {
            let mut parts = inner
                .trim_end_matches(')')
                .split('/')
                .next()?
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|part| !part.is_empty())
                .map(|part| match part.strip_suffix('%') {
                    Some(percent) => Some(percent.parse::<f64>().ok()? / 100. * 255.),
                    None => part.parse::<f64>().ok(),
                });
            [parts.next()??, parts.next()??, parts.next()??]
        }
        None => [color.r, color.g, color.b].map(|channel| (f64::from(channel) * 255.).round()),
    };
    let [r, g, b] = channels.map(|channel| channel.clamp(0., 255.) / 255.);
    Some(from_rgb(r, g, b))
}

fn from_rgb(r: f64, g: f64, b: f64) -> Hsl {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.;
    let d = max - min;
    let (mut h, mut s) = (0., 0.);
    if d != 0. {
        s = d / (1. - (2. * l - 1.).abs());
        h = if max == r {
            60. * (((g - b) / d) % 6.)
        } else if max == g {
            60. * ((b - r) / d + 2.)
        } else {
            60. * ((r - g) / d + 4.)
        };
    }
    if h < 0. {
        h += 360.;
    }
    Hsl { h, s: s * 100., l: l * 100. }
}

fn to_rgb(hsl: &Hsl) -> Rgba {
    let s = hsl.s.clamp(0., 100.) / 100.;
    let l = hsl.l.clamp(0., 100.) / 100.;
    let c = (1. - (2. * l - 1.).abs()) * s;
    let x = c * (1. - (((hsl.h / 60.) % 2.) - 1.).abs());
    let m = l - c / 2.;
    let (r, g, b) = match hsl.h {
        h if h < 60. => (c, x, 0.),
        h if h < 120. => (x, c, 0.),
        h if h < 180. => (0., c, x),
        h if h < 240. => (0., x, c),
        h if h < 300. => (x, 0., c),
        _ => (c, 0., x),
    };
    // Each channel is rounded to a byte, as the `#rrggbb` text holds it.
    let byte = |v: f64| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let rounded = ((v + m) * 255.).round().clamp(0., 255.) as u32;
        rounded
    };
    hex((byte(r) << 16) | (byte(g) << 8) | byte(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_renderer() {
        for (source, scheme, expected) in CASES {
            let got = derive_complement(source, *scheme, hex(0x010203));
            assert_eq!(got, hex(*expected), "{source} {scheme:?}");
        }
    }

    // Recorded from `deriveSimulatedColor` with the fallback `#010203`.
    include!("simulated_cases.rs");
}
