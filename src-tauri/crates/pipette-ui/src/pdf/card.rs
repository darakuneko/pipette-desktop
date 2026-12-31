// SPDX-License-Identifier: GPL-2.0-or-later
//! The thumbnail of an Analyze post (analyze-thumbnail.ts): a dark card with
//! the keyboard's name, the period and the count of keystrokes.

use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Pixmap, Point, Rect, SpreadMode, Transform,
};
use ttf_parser::Face;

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

fn advance(face: &Face, c: char, size: f32) -> f32 {
    let units = face.glyph_index(c).and_then(|id| face.glyph_hor_advance(id)).unwrap_or(0);
    f32::from(units) * size / f32::from(face.units_per_em())
}

fn width(face: &Face, text: &str, size: f32) -> f32 {
    text.chars().map(|c| advance(face, c, size)).sum()
}

/// `text`, or as much of it as fits `max` with an ellipsis.
fn truncated(face: &Face, text: &str, size: f32, max: f32) -> String {
    if width(face, text, size) <= max {
        return text.to_owned();
    }
    let mut kept: String = text.to_owned();
    while kept.pop().is_some() {
        if width(face, &kept, size) + advance(face, '\u{2026}', size) <= max {
            break;
        }
    }
    kept.push('\u{2026}');
    kept
}

/// Writes `text` with its baseline starting at `(x, y)`.
fn write(pixmap: &mut Pixmap, face: &Face, text: &str, y: f32, size: f32, rgb: u32) {
    let ink = paint(rgb);
    let scale = size / f32::from(face.units_per_em());
    let mut x = LEFT;
    for c in text.chars() {
        if let Some(path) = glyph(face, c) {
            // A glyph's y goes up.
            let at = Transform::from_row(scale, 0., 0., -scale, x, y);
            pixmap.fill_path(&path, &ink, FillRule::Winding, at, None);
        }
        x += advance(face, c, size);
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
    let (regular, bold) = (&fonts.regular, &fonts.bold);
    write(&mut pixmap, bold, "Analytics", 96., 44., 0xe2e8f0);
    let name = truncated(bold, keyboard, 30., (WIDTH as f32) - LEFT * 2.);
    write(&mut pixmap, bold, &name, 152., 30., 0xcbd5e1);
    write(&mut pixmap, regular, range, 220., 22., 0x94a3b8);
    write(&mut pixmap, regular, device, 252., 22., 0x94a3b8);
    write(&mut pixmap, bold, &total.to_string(), 380., 64., 0xf1f5f9);
    write(&mut pixmap, regular, "keystrokes", 410., 22., 0x94a3b8);
    jpeg(&pixmap, QUALITY)
}
