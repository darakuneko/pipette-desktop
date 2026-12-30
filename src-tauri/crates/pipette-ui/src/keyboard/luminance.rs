// SPDX-License-Identifier: GPL-2.0-or-later
//! Whether the default key label reads poorly on a fill, so that the label
//! takes the inverse colour (src/renderer/components/keyboard/
//! fill-luminance.ts). A new key fill is decided here for both themes; an
//! unknown fill keeps the default label.

use crate::theme::ColorScheme;

/// The registered fills: (fill, invert in light, invert in dark).
const FILL_INVERT_TABLE: &[(&str, bool, bool)] = &[
    ("var(--key-bg)", false, false),
    ("var(--key-bg-hover)", false, false),
    ("var(--key-mask-bg)", false, false),
    ("var(--key-bg-active)", true, true),
    ("var(--accent-alt)", true, true),
    ("var(--key-bg-multi-selected)", false, false),
    ("var(--success)", false, true),
    ("#ccffcc", false, true),
    ("var(--key-bg-duplicate)", false, true),
];

/// Hues within 30 degrees of red keep the white label.
fn is_red_hue(hue: f64) -> bool {
    let normalised = ((hue % 360.) + 360.) % 360.;
    normalised <= 30. || normalised >= 330.
}

/// The invert rule of a heatmap ramp colour of hue `hue`: both themes label
/// the ramp near-black, except on the red tail, which takes a white label.
pub fn inverts_on_hue(hue: f64, scheme: ColorScheme) -> bool {
    (scheme == ColorScheme::Dark) != is_red_hue(hue)
}

/// The number `[\d.]+` starts with, as `Number.parseFloat` reads it.
fn parse_decimal(digits: &str) -> Option<f64> {
    let mut dots = 0;
    let end = digits
        .find(|c: char| {
            dots += usize::from(c == '.');
            dots > 1
        })
        .unwrap_or(digits.len());
    digits.get(..end)?.parse().ok()
}

/// The hue and lightness of an `hsl(h, s%, l%)` string.
fn parse_hue_lightness(fill: &str) -> Option<(f64, f64)> {
    let head = fill.get(..4)?;
    if !head.eq_ignore_ascii_case("hsl(") {
        return None;
    }
    let inner = fill.get(4..)?.strip_suffix(')')?;
    let mut parts = inner.split(',').map(str::trim);
    let (hue, saturation, lightness) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let (negative, magnitude) = match hue.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, hue),
    };
    let lightness = lightness.strip_suffix('%')?;
    if !number(magnitude) || !number(saturation.strip_suffix('%')?) || !number(lightness) {
        return None;
    }
    let hue = parse_decimal(magnitude)?;
    Some((if negative { -hue } else { hue }, parse_decimal(lightness)?))
}

/// Whether the label on the fill `fill`, in its CSS notation, takes the
/// inverse colour.
pub fn should_invert_text(fill: &str, scheme: ColorScheme) -> bool {
    if let Some(&(_, light, dark)) = FILL_INVERT_TABLE.iter().find(|(name, ..)| *name == fill) {
        return match scheme {
            ColorScheme::Light => light,
            ColorScheme::Dark => dark,
        };
    }
    parse_hue_lightness(fill).is_some_and(|(hue, _)| inverts_on_hue(hue, scheme))
}
