// SPDX-License-Identifier: GPL-2.0-or-later
//! The colours of the picker, in the bytes the keyboard takes: hue,
//! saturation and value from 0 to 255 (`HSVColorPicker.tsx`).

/// A colour as the keyboard holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Hsv {
    pub hue: u8,
    pub sat: u8,
    pub val: u8,
}

/// The nearest byte of `value`, from 0 to 255.
pub(super) fn byte(value: f64) -> u8 {
    value.round().clamp(0., 255.) as u8
}

impl Hsv {
    pub(super) fn new(hue: u8, sat: u8, val: u8) -> Self {
        Self { hue, sat, val }
    }

    pub(super) fn rgb(self) -> (u8, u8, u8) {
        let degrees = f64::from(self.hue) / 255. * 360.;
        let (sat, val) = (f64::from(self.sat) / 255., f64::from(self.val) / 255.);
        let chroma = val * sat;
        let second = chroma * (1. - ((degrees / 60.) % 2. - 1.).abs());
        let base = val - chroma;
        let (r, g, b) = match degrees {
            d if d < 60. => (chroma, second, 0.),
            d if d < 120. => (second, chroma, 0.),
            d if d < 180. => (0., chroma, second),
            d if d < 240. => (0., second, chroma),
            d if d < 300. => (second, 0., chroma),
            _ => (chroma, 0., second),
        };
        (byte((r + base) * 255.), byte((g + base) * 255.), byte((b + base) * 255.))
    }

    pub(super) fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        let (r, g, b) = (f64::from(r) / 255., f64::from(g) / 255., f64::from(b) / 255.);
        let max = r.max(g).max(b);
        let delta = max - r.min(g).min(b);
        let mut degrees = if delta == 0. {
            0.
        } else if max == r {
            60. * (((g - b) / delta) % 6.)
        } else if max == g {
            60. * ((b - r) / delta + 2.)
        } else {
            60. * ((r - g) / delta + 4.)
        };
        if degrees < 0. {
            degrees += 360.;
        }
        let sat = if max == 0. { 0. } else { delta / max };
        Self::new(byte(degrees / 360. * 255.), byte(sat * 255.), byte(max * 255.))
    }

    /// The colour as `0xRRGGBB`.
    pub(super) fn packed(self) -> u32 {
        let (r, g, b) = self.rgb();
        u32::from_be_bytes([0, r, g, b])
    }

    /// The six digits of the colour, without `#`.
    pub(super) fn hex(self) -> String {
        format!("{:06X}", self.packed())
    }

    /// The colour of six hexadecimal digits, with or without `#`.
    pub(super) fn from_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
        Some(Self::from_rgb(r, g, b))
    }
}

/// Columns of the palette.
pub(super) const COLUMNS: usize = 10;

/// The hundred colours of the palette, a row after another: nine of the hues
/// from pale to dark, then the greys from white to black.
pub(super) fn palette() -> Vec<Hsv> {
    const ROWS: [(u8, u8); 9] = [
        (43, 255),
        (85, 255),
        (128, 255),
        (170, 255),
        (255, 255),
        (255, 213),
        (255, 170),
        (255, 128),
        (255, 64),
    ];
    let hues = ROWS.iter().flat_map(|&(sat, val)| {
        (0..COLUMNS).map(move |col| Hsv::new(byte(col as f64 * (256. / COLUMNS as f64)), sat, val))
    });
    let greys =
        (0..COLUMNS).map(|col| Hsv::new(0, 0, byte(255. - col as f64 * (255. / (COLUMNS - 1) as f64))));
    hues.chain(greys).collect()
}

/// The palette colour closest to `color`: hues are round, and count less the
/// greyer either colour is.
pub(super) fn nearest(palette: &[Hsv], color: Hsv) -> usize {
    let distance = |entry: &Hsv| {
        let raw = (f64::from(color.hue) - f64::from(entry.hue)).abs();
        let hue = raw.min(255. - raw);
        let weight = f64::from(color.sat.min(entry.sat)) / 255.;
        let sat = f64::from(color.sat) - f64::from(entry.sat);
        let val = f64::from(color.val) - f64::from(entry.val);
        hue * hue * weight + sat * sat + val * val
    };
    let mut best = (0, f64::INFINITY);
    for (index, entry) in palette.iter().enumerate() {
        let found = distance(entry);
        if found < best.1 {
            best = (index, found);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_convert_as_the_web_picker_does() {
        assert_eq!(Hsv::new(0, 255, 255).rgb(), (255, 0, 0));
        assert_eq!(Hsv::new(85, 255, 255).rgb(), (0, 255, 0));
        assert_eq!(Hsv::new(170, 255, 255).rgb(), (0, 0, 255));
        assert_eq!(Hsv::new(255, 255, 255).rgb(), (255, 0, 0));
        assert_eq!(Hsv::from_rgb(0, 0, 255), Hsv::new(170, 255, 255));
        assert_eq!(Hsv::from_rgb(128, 128, 128), Hsv::new(0, 0, 128));
        assert_eq!(Hsv::new(0, 0, 0).hex(), "000000");
    }

    #[test]
    fn hex_takes_six_digits_alone() {
        assert_eq!(Hsv::from_hex("#00ff00"), Some(Hsv::new(85, 255, 255)));
        assert_eq!(Hsv::from_hex("0000FF"), Some(Hsv::new(170, 255, 255)));
        for text in ["", "fff", "#1234567", "12345g", "+12345", "##000000"] {
            assert_eq!(Hsv::from_hex(text), None, "{text}");
        }
    }

    #[test]
    fn the_nearest_palette_colour_wraps_the_hue() {
        let palette = palette();
        assert_eq!(palette.len(), 100);
        assert_eq!(palette[99], Hsv::new(0, 0, 0));
        assert_eq!(nearest(&palette, Hsv::new(0, 255, 255)), 40);
        // A hue next to the end of the circle is red again.
        assert_eq!(nearest(&palette, Hsv::new(254, 255, 255)), 40);
        assert_eq!(nearest(&palette, Hsv::new(100, 0, 255)), 90);
    }
}
