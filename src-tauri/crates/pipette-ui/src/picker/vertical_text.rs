// SPDX-License-Identifier: GPL-2.0-or-later
//! A line of text turned a quarter clockwise (`writing-mode: vertical-rl`
//! with `text-orientation: sideways`), which glyph painting cannot do: it is
//! drawn as SVG text, in the colour of the text around it.

use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Pixels, SharedString, TextRun, TransformationMatrix, Window, black, canvas};

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            _ => out.push(c),
        }
    }
    out
}

/// The text at the size and line height of the window's text style, as wide
/// as a line is high.
pub(super) fn vertical_text(text: SharedString, window: &mut Window, cx: &App) -> impl IntoElement + use<> {
    let style = window.text_style();
    let size = style.font_size.to_pixels(window.rem_size());
    let line = style.line_height.to_pixels(size.into(), window.rem_size());
    let family = gpui_kit::component::ActiveTheme::theme(cx).font_family.clone();
    let font = gpui_kit::Font { family: family.clone(), ..style.font() };
    let run = TextRun {
        len: text.len(),
        font,
        color: black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let length = window.text_system().shape_line(text.clone(), size, &[run], None).width.ceil();
    // GPUI's name of the system font means nothing to the SVG renderer.
    let family = if family.starts_with('.') { "sans-serif".into() } else { family };
    let weight = style.font_weight.0;
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window, cx| {
            let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><text transform="translate({} {}) rotate(90)" font-family="'{}', 'Noto Sans CJK JP', sans-serif" font-size="{}" font-weight="{weight}" text-anchor="middle" dominant-baseline="central">{}</text></svg>"#,
                width / 2.,
                height / 2.,
                escape(&family),
                size.as_f32(),
                escape(&text),
            );
            let color = window.text_style().color;
            let svg = SharedString::from(svg);
            let painted = window.paint_svg(
                bounds,
                svg.clone(),
                Some(svg.as_bytes()),
                TransformationMatrix::unit(),
                color,
                cx,
            );
            if let Err(error) = painted {
                log::error!("picker: a turned label cannot be drawn: {error}");
            }
        },
    )
    .w(line)
    .h(length)
}
