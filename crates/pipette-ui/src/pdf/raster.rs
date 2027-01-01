// SPDX-License-Identifier: GPL-2.0-or-later
//! The thumbnail of a document: its first page at a pixel a point, drawn
//! from the same commands as the PDF, as a JPEG. The letters are those of
//! Liberation Sans, which has the widths of Helvetica.

use image::ExtendedColorType;
use image::codecs::jpeg::JpegEncoder;
use tiny_skia::{FillRule, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
use ttf_parser::{Face, OutlineBuilder};

use super::canvas::{Color, Document, Font, Op, Page, Style, Text, advance};

const REGULAR: &[u8] = include_bytes!("../../assets/fonts/LiberationSans-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../../assets/fonts/LiberationSans-Bold.ttf");
/// The shipped app's JPEG quality (`toDataURL('image/jpeg', 0.8)`).
const QUALITY: u8 = 80;
/// The miter limit a PDF starts with.
const MITER_LIMIT: f32 = 10.;

/// Why a thumbnail could not be drawn.
#[derive(Debug, thiserror::Error)]
pub enum ThumbnailError {
    #[error("The document has no page to draw")]
    Page,
    #[error("A bundled font cannot be read: {0}")]
    Font(#[from] ttf_parser::FaceParsingError),
    #[error(transparent)]
    Image(#[from] image::ImageError),
}

struct Outline(PathBuilder);

/// The path of the glyph of `c`, in font units with y upwards.
pub(super) fn glyph(face: &Face, c: char) -> Option<tiny_skia::Path> {
    let mut outline = Outline(PathBuilder::new());
    face.outline_glyph(face.glyph_index(c)?, &mut outline)?;
    outline.0.finish()
}

/// The bundled faces: Liberation Sans Regular and Bold.
pub(super) struct Fonts {
    pub(super) regular: Face<'static>,
    pub(super) bold: Face<'static>,
}

impl Fonts {
    pub(super) fn load() -> Result<Self, ThumbnailError> {
        Ok(Self { regular: Face::parse(REGULAR, 0)?, bold: Face::parse(BOLD, 0)? })
    }
}

/// `pixmap`, whose page is opaque, as a JPEG of `quality`.
pub(super) fn jpeg(pixmap: &Pixmap, quality: u8) -> Result<Vec<u8>, ThumbnailError> {
    // An opaque page's premultiplied channels are its colours.
    let pixels: Vec<u8> = pixmap.data().as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, quality).encode(
        &pixels,
        pixmap.width(),
        pixmap.height(),
        ExtendedColorType::Rgb8,
    )?;
    Ok(jpeg)
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}

fn paint(color: Color) -> Paint<'static> {
    let [r, g, b] = color.parts.map(|part| part.clamp(0., 1.) as f32);
    let (g, b) = if color.gray { (r, r) } else { (g, b) };
    let mut paint = Paint::default();
    if let Some(color) = tiny_skia::Color::from_rgba(r, g, b, 1.) {
        paint.set_color(color);
    }
    paint.anti_alias = true;
    paint
}

fn write_text(pixmap: &mut Pixmap, fonts: &Fonts, text: &Text, to_page: Transform) {
    // Nothing on a first page is italic: that face writes the macros' texts,
    // which come after the keymap.
    let face = if text.font == Font::Bold { &fonts.bold } else { &fonts.regular };
    let scale = text.size as f32 / f32::from(face.units_per_em());
    let ink = paint(text.color);
    let mut x = text.at.0;
    for &byte in &text.bytes {
        if let Some(path) = glyph(face, char::from(byte)) {
            let glyph_to_page = Transform::from_row(scale, 0., 0., scale, x as f32, text.at.1 as f32);
            let transform = to_page.pre_concat(glyph_to_page);
            pixmap.fill_path(&path, &ink, FillRule::Winding, transform, None);
        }
        x += advance(text.font, byte) * text.size;
    }
}

fn draw(pixmap: &mut Pixmap, fonts: &Fonts, page: &Page) {
    // A PDF counts from the bottom.
    let mut to_page = Transform::from_row(1., 0., 0., -1., 0., page.height as f32);
    let mut saved = Vec::new();
    let mut path = PathBuilder::new();
    let mut fill = paint(Color { parts: [0.; 3], gray: true, digits: 2 });
    let mut stroke = fill.clone();
    let mut width = 1.;
    for op in &page.ops {
        match op {
            Op::LineWidth(value) => width = *value as f32,
            Op::Stroke(color) => stroke = paint(*color),
            Op::Fill(color) => fill = paint(*color),
            Op::Move(x, y) => path.move_to(*x as f32, *y as f32),
            Op::Line(x, y) => path.line_to(*x as f32, *y as f32),
            Op::Curve(p) => {
                let [x1, y1, x2, y2, x, y] = p.map(|v| v as f32);
                path.cubic_to(x1, y1, x2, y2, x, y);
            }
            Op::Close => path.close(),
            Op::Paint(style) => {
                let Some(shape) = std::mem::take(&mut path).finish() else { continue };
                if *style == Style::FillStroke {
                    pixmap.fill_path(&shape, &fill, FillRule::Winding, to_page, None);
                }
                let line = Stroke {
                    width,
                    miter_limit: MITER_LIMIT,
                    line_join: LineJoin::Miter,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&shape, &stroke, &line, to_page, None);
            }
            Op::Save => saved.push((to_page, fill.clone(), stroke.clone(), width)),
            Op::Restore => {
                if let Some(state) = saved.pop() {
                    (to_page, fill, stroke, width) = state;
                }
            }
            Op::Transform(m) => {
                let [a, b, c, d, e, f] = m.map(|v| v as f32);
                to_page = to_page.pre_concat(Transform::from_row(a, b, c, d, e, f));
            }
            Op::Text(text) => write_text(pixmap, fonts, text, to_page),
        }
    }
}

impl Document {
    /// The first page as a JPEG file, a pixel to a point.
    pub fn thumbnail(&self) -> Result<Vec<u8>, ThumbnailError> {
        let page = self.pages.first().ok_or(ThumbnailError::Page)?;
        let (width, height) = (page.width.ceil() as u32, page.height.ceil() as u32);
        let mut pixmap = Pixmap::new(width, height).ok_or(ThumbnailError::Page)?;
        pixmap.fill(tiny_skia::Color::WHITE);
        draw(&mut pixmap, &Fonts::load()?, page);
        jpeg(&pixmap, QUALITY)
    }
}
