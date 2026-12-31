// SPDX-License-Identifier: GPL-2.0-or-later
//! The CSS colour notations and colour operations the theme uses.

use gpui_kit::Rgba;

/// A colour from a `0xrrggbb` literal.
pub fn hex(value: u32) -> Rgba {
    gpui_kit::rgb(value)
}

/// `color` with its alpha multiplied by `factor`: what Tailwind's `/N`
/// opacity modifier and a `color-mix(..., transparent)` give.
pub fn with_alpha(color: Rgba, factor: f32) -> Rgba {
    Rgba { a: color.a * factor, ..color }
}

/// `color-mix(in srgb, a <pa>, b <pb>)`, with the two weights summing to one.
/// The channels are mixed premultiplied by alpha, as CSS does.
pub fn mix_srgb(a: Rgba, pa: f32, b: Rgba, pb: f32) -> Rgba {
    let alpha = a.a * pa + b.a * pb;
    if alpha <= 0. {
        return Rgba { r: 0., g: 0., b: 0., a: 0. };
    }
    let channel = |x: f32, y: f32| (x * a.a * pa + y * b.a * pb) / alpha;
    Rgba { r: channel(a.r, b.r), g: channel(a.g, b.g), b: channel(a.b, b.b), a: alpha }
}

/// Parses `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`,
/// `hsl()` and `hsla()`; `None` for anything else.
pub fn parse_css_color(value: &str) -> Option<Rgba> {
    let value = value.trim();
    if let Some(digits) = value.strip_prefix('#') {
        return parse_hex(digits);
    }
    let lower = value.to_ascii_lowercase();
    let (name, rest) = lower.split_once('(')?;
    let inner = rest.strip_suffix(')')?;
    let parts: Vec<&str> = inner
        .split(|c: char| c.is_whitespace() || c == ',' || c == '/')
        .filter(|part| !part.is_empty())
        .collect();
    if !(3..=4).contains(&parts.len()) {
        return None;
    }
    let alpha = match parts.get(3) {
        Some(part) => number_or_percent(part, 1.)?.clamp(0., 1.),
        None => 1.,
    };
    match name {
        "rgb" | "rgba" => {
            let channel = |part: &str| Some((number_or_percent(part, 255.)? / 255.).clamp(0., 1.));
            Some(Rgba { r: channel(parts[0])?, g: channel(parts[1])?, b: channel(parts[2])?, a: alpha })
        }
        "hsl" | "hsla" => {
            let hue = parse_hue_degrees(parts[0])?.rem_euclid(360.);
            let saturation = parts[1].trim_end_matches('%').parse::<f32>().ok()?.clamp(0., 100.) / 100.;
            let lightness = parts[2].trim_end_matches('%').parse::<f32>().ok()?.clamp(0., 100.) / 100.;
            let channel = |offset: f32| {
                let k = (offset + hue / 30.) % 12.;
                let chroma = saturation * lightness.min(1. - lightness);
                lightness - chroma * (k - 3.).min(9. - k).clamp(-1., 1.)
            };
            Some(Rgba { r: channel(0.), g: channel(8.), b: channel(4.), a: alpha })
        }
        _ => None,
    }
}

/// A plain number, or a percentage of `full`.
fn number_or_percent(token: &str, full: f32) -> Option<f32> {
    match token.strip_suffix('%') {
        Some(percent) => Some(percent.parse::<f32>().ok()? / 100. * full),
        None => token.parse().ok(),
    }
}

/// A CSS `<angle>` in degrees; a number without a unit is degrees.
fn parse_hue_degrees(token: &str) -> Option<f32> {
    let units: [(&str, f32); 4] =
        [("deg", 1.), ("grad", 0.9), ("rad", 180. / std::f32::consts::PI), ("turn", 360.)];
    for (unit, factor) in units {
        if let Some(number) = token.strip_suffix(unit) {
            return Some(number.parse::<f32>().ok()? * factor);
        }
    }
    token.parse().ok()
}

fn parse_hex(digits: &str) -> Option<Rgba> {
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let long: String = match digits.len() {
        3 | 4 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => digits.to_owned(),
        _ => return None,
    };
    let byte = |at: usize| u8::from_str_radix(long.get(at..at + 2)?, 16).ok().map(|v| f32::from(v) / 255.);
    Some(Rgba { r: byte(0)?, g: byte(2)?, b: byte(4)?, a: if long.len() == 8 { byte(6)? } else { 1. } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(a: Rgba, b: Rgba) {
        for (x, y) in [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)] {
            assert!((x - y).abs() < 0.003, "{a:?} != {b:?}");
        }
    }

    #[test]
    fn every_hex_length_is_read() {
        same(parse_css_color("#fff").expect("short"), hex(0xffffff));
        same(parse_css_color("#1a1d27").expect("long"), hex(0x1a1d27));
        same(parse_css_color("#f008").expect("short alpha"), Rgba { r: 1., g: 0., b: 0., a: 136. / 255. });
        same(parse_css_color("#00ff0080").expect("long alpha"), Rgba { r: 0., g: 1., b: 0., a: 128. / 255. });
        assert_eq!(parse_css_color("#12345"), None);
        assert_eq!(parse_css_color("#zzz"), None);
    }

    #[test]
    fn functions_are_read_in_both_syntaxes() {
        same(parse_css_color("rgb(255, 0, 0)").expect("commas"), hex(0xff0000));
        same(parse_css_color("rgb(0 255 0 / 50%)").expect("spaces"), Rgba { r: 0., g: 1., b: 0., a: 0.5 });
        same(
            parse_css_color("RGBA(100%, 0%, 0%, 0.25)").expect("percent"),
            Rgba { r: 1., g: 0., b: 0., a: 0.25 },
        );
        same(parse_css_color("hsl(120, 100%, 50%)").expect("hsl"), hex(0x00ff00));
        same(parse_css_color("hsl(0.5turn 100% 50%)").expect("turn"), hex(0x00ffff));
        same(parse_css_color("hsla(240deg, 100%, 50%, 1)").expect("deg"), hex(0x0000ff));
        assert_eq!(parse_css_color("rgb(foo)"), None);
        assert_eq!(parse_css_color("red"), None);
    }

    #[test]
    fn mixing_with_transparent_keeps_the_colour() {
        let transparent = Rgba { r: 0., g: 0., b: 0., a: 0. };
        same(mix_srgb(hex(0x2563eb), 0.18, transparent, 0.82), with_alpha(hex(0x2563eb), 0.18));
    }
}
