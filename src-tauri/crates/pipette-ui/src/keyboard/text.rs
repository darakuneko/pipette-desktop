// SPDX-License-Identifier: GPL-2.0-or-later
//! Legends: shaped once and painted glyph by glyph, so that a colour change
//! needs no new shaping; turned legends are rasterised from SVG text, which
//! GPUI's glyphs cannot be.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{
    App, AppContext as _, Bounds, Font, FontWeight, Global, LineLayout, Pixels, Point, Rgba, SharedString,
    SvgTextFont, TextRun, TransformationMatrix, Window, black, point, px,
};

/// The sans-serif fonts a browser picks for the keyboard's SVG text, by
/// preference.
#[cfg(target_os = "linux")]
const LABEL_FONTS: &[&str] = &["DejaVu Sans", "Noto Sans", "Liberation Sans"];
#[cfg(target_os = "macos")]
const LABEL_FONTS: &[&str] = &["Helvetica"];
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const LABEL_FONTS: &[&str] = &["Arial"];

/// The gothic fonts for Japanese legends, by preference. Upright and turned
/// legends name the same one, so that both show the same letter forms.
#[cfg(target_os = "linux")]
const JAPANESE_FONTS: &[&str] =
    &["Noto Sans CJK JP", "Noto Sans JP", "IPAexGothic", "IPAGothic", "Droid Sans Fallback"];
#[cfg(target_os = "macos")]
const JAPANESE_FONTS: &[&str] = &["Hiragino Sans", "Hiragino Kaku Gothic ProN"];
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const JAPANESE_FONTS: &[&str] = &["Yu Gothic UI", "Meiryo", "MS Gothic"];

/// GPUI's name of the system UI font, when none of the above is installed.
const SYSTEM_FONT: &str = ".SystemUIFont";

/// The font families of key legends: the sans-serif one, and the gothic one
/// of a line with Japanese in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LabelFonts {
    pub(super) latin: SharedString,
    pub(super) japanese: SharedString,
}

impl Global for LabelFonts {}

/// Whether the line has kana, kanji or full-width characters.
fn is_japanese(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c,
            '\u{3000}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' | '\u{3400}'..='\u{4dbf}'
            | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}'
        )
    })
}

impl LabelFonts {
    /// The first installed font of each list; the sans-serif one stands in
    /// where no gothic one is found.
    fn pick(installed: &[String]) -> Self {
        let first = |wanted: &[&'static str]| {
            wanted.iter().find(|name| installed.iter().any(|known| known == *name)).copied()
        };
        let latin = first(LABEL_FONTS).unwrap_or(SYSTEM_FONT);
        let japanese = first(JAPANESE_FONTS).unwrap_or(latin);
        Self { latin: latin.into(), japanese: japanese.into() }
    }

    /// The family a line is drawn with.
    fn family(&self, text: &str) -> &SharedString {
        if is_japanese(text) { &self.japanese } else { &self.latin }
    }
}

pub(super) fn label_fonts(cx: &mut App) -> LabelFonts {
    if let Some(fonts) = cx.try_global::<LabelFonts>() {
        return fonts.clone();
    }
    let fonts = LabelFonts::pick(&cx.text_system().all_font_names());
    cx.set_global(fonts.clone());
    fonts
}

/// How long after the start the fonts of turned legends are loaded.
const PRIME_DELAY: Duration = Duration::from_secs(1);

/// Loads, once the app has settled, what the first turned key would otherwise
/// wait for: the font database of the SVG renderer and the fonts of the
/// legends. It runs off the main thread.
pub fn prime_turned_legends(cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(PRIME_DELAY).await;
        cx.update(|cx| {
            let fonts = label_fonts(cx);
            let renderer = cx.svg_renderer();
            cx.background_spawn(async move {
                for (family, text) in [(fonts.latin, "A"), (fonts.japanese, "\u{3042}")] {
                    let family = svg_family(&family);
                    let font = SvgTextFont { family: &family, size: 12., weight: "normal", style: "normal" };
                    // Only the loading matters; a failure shows when a key
                    // is drawn.
                    let _ = renderer.measure_text_width(text, &font);
                }
            })
            .detach();
        });
    })
    .detach();
}

/// The `font-family` list that names `family` in an SVG document.
fn svg_family(family: &str) -> String {
    if family == SYSTEM_FONT { "sans-serif".into() } else { format!("'{family}', sans-serif") }
}

/// The fonts to shape with; the "central" baseline is that of the sans-serif
/// one, as the browser takes it from the first font of the text.
#[derive(Clone)]
pub(super) struct Shaper {
    fonts: LabelFonts,
}

impl Shaper {
    pub(super) fn new(fonts: LabelFonts) -> Self {
        Self { fonts }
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
        let font = |family: &SharedString| Font {
            family: family.clone(),
            weight: FontWeight::NORMAL,
            ..Font::default()
        };
        let system = window.text_system();
        let run = TextRun {
            len: text.len(),
            font: font(self.fonts.family(text)),
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let layout = system.layout_line(text.clone(), size, std::slice::from_ref(&run), None);
        let id = system.resolve_font(&font(&self.fonts.latin));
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
        fonts: &LabelFonts,
        text: &str,
        (size, width): (f64, f64),
        degrees: f64,
        center: Point<Pixels>,
        zoom: f32,
    ) -> Self {
        // The renderer draws a whole line with the first family it has, and
        // picks any font that has the letters that one lacks.
        let family = svg_family(fonts.family(text));
        // Room for tall glyphs, and for a width that differs a little from
        // the one the window's text system measured.
        let (box_width, box_height) = (width + size, size * 1.8);
        let (sin, cos) = degrees.to_radians().sin_cos();
        let picture_width = (box_width * cos.abs() + box_height * sin.abs()).ceil();
        let picture_height = (box_width * sin.abs() + box_height * cos.abs()).ceil();
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{picture_width}" height="{picture_height}"><text transform="translate({} {}) rotate({degrees})" font-family="{family}" font-size="{size}" text-anchor="middle" dominant-baseline="central">"#,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_japanese_line_names_the_gothic_font_upright_and_turned() {
        let installed: Vec<String> =
            [LABEL_FONTS, JAPANESE_FONTS].concat().iter().map(|name| (*name).to_owned()).collect();
        let fonts = LabelFonts::pick(&installed);
        assert_eq!((&*fonts.latin, &*fonts.japanese), (LABEL_FONTS[0], JAPANESE_FONTS[0]));
        for text in ["\u{5909}\u{63db}", "\u{30ab}\u{30ca}", "\u{ff21}", "LT \u{3042}"] {
            assert_eq!(fonts.family(text), &fonts.japanese, "{text}");
            let turned = TurnedText::new(&fonts, text, (12., 20.), 15., Point::default(), 1.);
            let first = format!(r#"font-family="'{}', sans-serif""#, fonts.japanese);
            assert!(turned.svg.contains(&first), "{}", turned.svg);
        }
        for text in ["Esc", "!", "\u{25bd}", "\u{a5}"] {
            assert_eq!(fonts.family(text), &fonts.latin, "{text}");
        }
        let none = LabelFonts::pick(&[]);
        assert_eq!((&*none.latin, &*none.japanese), (SYSTEM_FONT, SYSTEM_FONT));
    }
}
