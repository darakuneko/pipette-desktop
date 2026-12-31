// SPDX-License-Identifier: GPL-2.0-or-later
//! The thumbnail of an Analyze post (analyze-thumbnail.ts): a dark card with
//! the keyboard's name, the period and the count of keystrokes.

use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Pixmap, Point, Rect, SpreadMode, Transform,
};
use ttf_parser::Face;

use super::card_text::{Glyph, SystemFonts};
use super::raster::{Fonts, ThumbnailError, glyph, jpeg};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 450;
const LEFT: f32 = 48.;
/// The shipped app's JPEG quality (`toDataURL('image/jpeg', 0.85)`).
const QUALITY: u8 = 85;

fn color(rgb: u32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color::from_rgba8(r, g, b, 255)
}

fn paint(rgb: u32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(color(rgb));
    paint.anti_alias = true;
    paint
}

/// A face of the card and the system's fonts behind it.
struct Type<'a> {
    face: &'a Face<'a>,
    bold: bool,
    system: &'a mut SystemFonts,
}

impl Type<'_> {
    fn glyph(&mut self, c: char) -> Option<Glyph> {
        match self.face.glyph_index(c) {
            Some(id) => Some(Glyph {
                path: glyph(self.face, c),
                units_per_em: f32::from(self.face.units_per_em()),
                advance: f32::from(self.face.glyph_hor_advance(id).unwrap_or(0)),
            }),
            None => self.system.glyph(c, self.bold),
        }
    }

    fn advance(&mut self, c: char, size: f32) -> f32 {
        self.glyph(c).map_or(0., |glyph| glyph.advance * size / glyph.units_per_em)
    }

    fn width(&mut self, text: &str, size: f32) -> f32 {
        text.chars().map(|c| self.advance(c, size)).sum()
    }

    /// `text`, or as much of it as fits `max` with an ellipsis.
    fn truncated(&mut self, text: &str, size: f32, max: f32) -> String {
        if self.width(text, size) <= max {
            return text.to_owned();
        }
        let mut kept: String = text.to_owned();
        while kept.pop().is_some() {
            if self.width(&kept, size) + self.advance('\u{2026}', size) <= max {
                break;
            }
        }
        kept.push('\u{2026}');
        kept
    }

    /// Writes `text` with its baseline starting at `(LEFT, y)`.
    fn write(&mut self, pixmap: &mut Pixmap, text: &str, y: f32, size: f32, rgb: u32) {
        let ink = paint(rgb);
        let mut x = LEFT;
        for c in text.chars() {
            let Some(glyph) = self.glyph(c) else { continue };
            let scale = size / glyph.units_per_em;
            if let Some(path) = &glyph.path {
                // A glyph's y goes up.
                let at = Transform::from_row(scale, 0., 0., -scale, x, y);
                pixmap.fill_path(path, &ink, FillRule::Winding, at, None);
            }
            x += glyph.advance * scale;
        }
    }
}

fn fill(pixmap: &mut Pixmap, height: f32, paint: &Paint) {
    if let Some(rect) = Rect::from_xywh(0., 0., WIDTH as f32, height) {
        pixmap.fill_rect(rect, paint, Transform::identity(), None);
    }
}

/// The card of the keystrokes `total` of `keyboard` over `range`, from the
/// devices `device`, as a JPEG.
pub fn analyze_card(
    keyboard: &str,
    range: &str,
    total: u64,
    device: &str,
) -> Result<Vec<u8>, ThumbnailError> {
    let fonts = Fonts::load()?;
    let mut pixmap = Pixmap::new(WIDTH, HEIGHT).ok_or(ThumbnailError::Page)?;
    let mut background = paint(0x0f172a);
    let stops = vec![GradientStop::new(0., color(0x0f172a)), GradientStop::new(1., color(0x1e293b))];
    let (top, bottom) = (Point::from_xy(0., 0.), Point::from_xy(0., HEIGHT as f32));
    if let Some(shader) = LinearGradient::new(top, bottom, stops, SpreadMode::Pad, Transform::identity()) {
        background.shader = shader;
    }
    fill(&mut pixmap, HEIGHT as f32, &background);
    fill(&mut pixmap, 6., &paint(0x0ea5e9));
    let mut system = SystemFonts::default();
    let mut bold = Type { face: &fonts.bold, bold: true, system: &mut system };
    bold.write(&mut pixmap, "Analytics", 96., 44., 0xe2e8f0);
    let name = bold.truncated(keyboard, 30., (WIDTH as f32) - LEFT * 2.);
    bold.write(&mut pixmap, &name, 152., 30., 0xcbd5e1);
    bold.write(&mut pixmap, &total.to_string(), 380., 64., 0xf1f5f9);
    let mut regular = Type { face: &fonts.regular, bold: false, system: &mut system };
    regular.write(&mut pixmap, range, 220., 22., 0x94a3b8);
    regular.write(&mut pixmap, device, 252., 22., 0x94a3b8);
    regular.write(&mut pixmap, "keystrokes", 410., 22., 0x94a3b8);
    jpeg(&pixmap, QUALITY)
}
