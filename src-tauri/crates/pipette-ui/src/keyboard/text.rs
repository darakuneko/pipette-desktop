// SPDX-License-Identifier: GPL-2.0-or-later
//! Legends: shaped once and painted glyph by glyph, so that a colour change
//! needs no new shaping; turned legends are rasterised from SVG text, which
//! GPUI's glyphs cannot be.

use std::sync::Arc;

use gpui_kit::{
    App, Bounds, Font, FontWeight, Global, LineLayout, Pixels, Point, Rgba, SharedString, TextRun,
    TransformationMatrix, Window, black, point, px,
};

/// The sans-serif fonts a browser picks for the keyboard's SVG text, by
/// preference.
#[cfg(target_os = "linux")]
const LABEL_FONTS: &[&str] = &["DejaVu Sans", "Noto Sans", "Liberation Sans"];
#[cfg(target_os = "macos")]
const LABEL_FONTS: &[&str] = &["Helvetica"];
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const LABEL_FONTS: &[&str] = &["Arial"];

/// GPUI's name of the system UI font, when none of the above is installed.
const SYSTEM_FONT: &str = ".SystemUIFont";

struct LabelFont(SharedString);

impl Global for LabelFont {}

/// The font family of key legends.
pub(super) fn label_font_family(cx: &mut App) -> SharedString {
    if let Some(font) = cx.try_global::<LabelFont>() {
        return font.0.clone();
    }
    let installed = cx.text_system().all_font_names();
    let family = LABEL_FONTS
        .iter()
        .find(|name| installed.iter().any(|known| known == *name))
        .map_or(SYSTEM_FONT, |name| name);
    let family = SharedString::from(family);
    cx.set_global(LabelFont(family.clone()));
    family
}

/// A font to shape with, and where its "central" baseline lies.
#[derive(Clone)]
pub(super) struct Shaper {
    font: Font,
}

impl Shaper {
    pub(super) fn new(family: SharedString) -> Self {
        Self { font: Font { family, weight: FontWeight::NORMAL, ..Font::default() } }
    }

    /// Shapes `text` and places it centred on `center`, as SVG's
    /// `text-anchor: middle` with `dominant-baseline: central` does.
    pub(super) fn line(
        &self,
        text: &SharedString,
        size: Pixels,
        center: Point<Pixels>,
        window: &mut Window,
    ) -> ShapedText {
        let system = window.text_system();
        let run = TextRun {
            len: text.len(),
            font: self.font.clone(),
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let layout = system.layout_line(text.clone(), size, std::slice::from_ref(&run), None);
        let id = system.resolve_font(&self.font);
        // The sign of the descent differs between text systems.
        let central = (system.ascent(id, size) - system.descent(id, size).abs()) * 0.5;
        let origin = point(center.x - layout.width * 0.5, center.y + central);
        ShapedText { layout, origin }
    }
}

/// A shaped line; `origin` is the left end of its baseline, relative to the
/// widget.
pub(super) struct ShapedText {
    layout: Arc<LineLayout>,
    origin: Point<Pixels>,
}

impl ShapedText {
    pub(super) fn width(&self) -> Pixels {
        self.layout.width
    }

    pub(super) fn paint(&self, widget: Point<Pixels>, color: Rgba, window: &mut Window) {
        let origin = widget + self.origin;
        let color = color.into();
        for run in &self.layout.runs {
            for glyph in run.glyphs.iter() {
                let at = origin + glyph.position;
                let size = self.layout.font_size;
                // A glyph that cannot be rasterised is left out.
                let _ = if glyph.is_emoji {
                    window.paint_emoji(at, run.font_id, glyph.id, size)
                } else {
                    window.paint_glyph(at, run.font_id, glyph.id, size, color)
                };
            }
        }
    }
}

fn escape(xml: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => xml.push_str("&amp;"),
            '<' => xml.push_str("&lt;"),
            '>' => xml.push_str("&gt;"),
            '"' => xml.push_str("&quot;"),
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            _ => xml.push(c),
        }
    }
}

/// A turned line of a legend as a picture: an SVG document tight around the
/// text, painted tinted with one colour. Equal legends at equal angles are
/// one document, rasterised once.
pub(super) struct TurnedText {
    svg: SharedString,
    /// Where the picture goes, relative to the widget, in window pixels.
    bounds: Bounds<Pixels>,
}

impl TurnedText {
    /// `text` at `size` design pixels, `width` wide, turned by `degrees`;
    /// `center` is its turned centre relative to the widget.
    pub(super) fn new(
        family: &str,
        text: &str,
        (size, width): (f64, f64),
        degrees: f64,
        center: Point<Pixels>,
        zoom: f32,
    ) -> Self {
        let family = if family == SYSTEM_FONT { "sans-serif" } else { family };
        // Room for tall glyphs, and for a width that differs a little from
        // the one the window's text system measured.
        let (box_width, box_height) = (width + size, size * 1.8);
        let (sin, cos) = degrees.to_radians().sin_cos();
        let picture_width = (box_width * cos.abs() + box_height * sin.abs()).ceil();
        let picture_height = (box_width * sin.abs() + box_height * cos.abs()).ceil();
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{picture_width}" height="{picture_height}"><text transform="translate({} {}) rotate({degrees})" font-family="'{family}', 'Noto Sans CJK JP', 'Noto Sans JP', sans-serif" font-size="{size}" text-anchor="middle" dominant-baseline="central">"#,
            picture_width / 2.,
            picture_height / 2.,
        );
        escape(&mut svg, text);
        svg.push_str("</text></svg>");
        let extent = gpui_kit::size(px(picture_width as f32 * zoom), px(picture_height as f32 * zoom));
        let origin = point(center.x - extent.width * 0.5, center.y - extent.height * 0.5);
        Self { svg: svg.into(), bounds: Bounds::new(origin, extent) }
    }

    pub(super) fn paint(&self, widget: Point<Pixels>, color: Rgba, window: &mut Window, cx: &App) {
        let bounds = Bounds::new(widget + self.bounds.origin, self.bounds.size);
        // The document is the cache key of the rasterised mask.
        let painted = window.paint_svg(
            bounds,
            self.svg.clone(),
            Some(self.svg.as_bytes()),
            TransformationMatrix::unit(),
            color.into(),
            cx,
        );
        if let Err(error) = painted {
            eprintln!("keyboard: a turned legend cannot be drawn: {error}");
        }
    }
}
