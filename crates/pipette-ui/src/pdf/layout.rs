// SPDX-License-Identifier: GPL-2.0-or-later
//! The exports of the layout options (pdf-layout-export.ts): the outlines of
//! the keys, for the options as they are or for each choice of each option.

use pipette_layout::{KleKey, LayoutOption, LayoutOptionValues, visible_keys};

use super::canvas::{Align, Canvas, Document, Font};
use super::keys::{
    BORDER_PAD, Bounds, FOOTER_HEIGHT, MARGIN, PAGE_WIDTH, Placing, SPACING, USABLE_WIDTH, bordered, bounds,
    encoder_shape, footer_text, key_shape, sanitize, trim, turned,
};

const VARIANT_HEADER: f64 = 5.;
const VARIANT_GAP: f64 = 3.;
const HEADER_LINE: f64 = 5.;
const HEADER_BASELINE: f64 = 4.;
const HEADER_GAP: f64 = 3.;
/// What a line of the header holds, in characters.
const HEADER_CHARS: usize = 80;
/// No page is higher than it is wide.
const MAX_HEIGHT: f64 = PAGE_WIDTH;

/// A definition's keys and options, with the values chosen.
pub struct LayoutSheet {
    pub device_name: String,
    /// Every key, those of options not chosen included.
    pub keys: Vec<KleKey>,
    pub options: Vec<LayoutOption>,
    pub values: LayoutOptionValues,
}

fn draw_keyboard(canvas: &mut Canvas, keys: &[KleKey], at: Placing) {
    canvas.set_font(Font::Normal);
    for key in keys {
        turned(canvas, key, at, |canvas| {
            if key.is_encoder() {
                encoder_shape(canvas, key, at);
            } else {
                key_shape(canvas, key, at);
            }
        });
    }
}

/// `text` over lines of at most [`HEADER_CHARS`], broken between its parts.
fn header_lines(text: &str) -> Vec<String> {
    let mut parts = text.split(" / ");
    let mut current = parts.next().unwrap_or_default().to_owned();
    let mut lines = Vec::new();
    for part in parts {
        let candidate = format!("{current} / {part}");
        if candidate.chars().count() > HEADER_CHARS {
            lines.push(current);
            current = part.to_owned();
        } else {
            current = candidate;
        }
    }
    if lines.is_empty() {
        return vec![text.to_owned()];
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn header_height(lines: usize) -> f64 {
    lines as f64 * HEADER_LINE + HEADER_GAP
}

/// An option that is on or off has no choices of its own.
fn is_switch(option: &LayoutOption) -> bool {
    option.labels.len() <= 1
}

fn label_at(option: &LayoutOption, at: usize) -> String {
    let label = option.labels.get(at).map(String::as_str).unwrap_or_default();
    trim(&sanitize(label)).to_owned()
}

/// What `values` choose, as "Name: Choice" and the names of the switches that
/// are on; `fallback` when that says nothing.
fn state_header(options: &[LayoutOption], values: &LayoutOptionValues, fallback: &str) -> String {
    let mut parts = Vec::new();
    for option in options {
        let value = values.get(&option.index).copied().unwrap_or(0);
        if is_switch(option) {
            let name = label_at(option, 0);
            if value != 0 && !name.is_empty() {
                parts.push(name);
            }
        } else {
            let name = label_at(option, 0);
            let choice = label_at(option, value as usize + 1);
            if !name.is_empty() && !choice.is_empty() {
                parts.push(format!("{name}: {choice}"));
            } else if !choice.is_empty() {
                parts.push(choice);
            }
        }
    }
    if parts.is_empty() { fallback.to_owned() } else { parts.join(" / ") }
}

fn write_header(canvas: &mut Canvas, lines: &[String]) {
    canvas.set_font(Font::Bold);
    canvas.set_font_size(12.);
    canvas.set_text_gray(0);
    for (i, line) in lines.iter().enumerate() {
        let y = MARGIN + i as f64 * HEADER_LINE + HEADER_BASELINE;
        canvas.text(line, MARGIN, y, Align::Left, false);
    }
}

fn write_footer(canvas: &mut Canvas, text: &str, height: f64) {
    canvas.set_font(Font::Normal);
    canvas.set_font_size(7.);
    canvas.set_text_gray(150);
    canvas.text(text, PAGE_WIDTH / 2., height - MARGIN, Align::Center, false);
}

/// The height of a keyboard's border at `scale`.
fn border_height(bounds: Bounds, scale: f64) -> f64 {
    bounds.height * scale - scale * SPACING + BORDER_PAD * 2.
}

/// One page of an option's choices.
struct Choices {
    header: Vec<String>,
    keyboards: Vec<(Vec<KleKey>, Bounds)>,
    scale: f64,
    height: f64,
}

/// The pages of the choices of `option`, the others staying as chosen.
fn choice_pages(sheet: &LayoutSheet, option: &LayoutOption) -> Vec<Choices> {
    let fallback = format!("Option {}", option.index);
    let name = label_at(option, 0);
    let name = if name.is_empty() { fallback } else { name };
    let choices = if is_switch(option) { 2 } else { option.labels.len() - 1 };
    let values_of = |choice: usize| {
        let mut values = sheet.values.clone();
        values.insert(option.index, u32::try_from(choice).unwrap_or(u32::MAX));
        values
    };
    let keyboards: Vec<(Vec<KleKey>, Bounds)> = (0..choices)
        .map(|choice| {
            let keys = visible_keys(&sheet.keys, &values_of(choice));
            let bounds = bounds(&keys);
            (keys, bounds)
        })
        .collect();
    let widest = keyboards.iter().map(|(_, b)| b.width).fold(0., f64::max);
    let highest = keyboards.iter().map(|(_, b)| b.height).fold(0., f64::max);
    if widest == 0. || highest == 0. {
        return Vec::new();
    }
    let room = MAX_HEIGHT - (MARGIN * 2. + header_height(1) + FOOTER_HEIGHT);
    // At least one choice fits on a page.
    let fits = (room - VARIANT_HEADER - BORDER_PAD * 2. - VARIANT_GAP) / highest;
    let scale = (USABLE_WIDTH / widest).min(fits);
    let block = VARIANT_HEADER + highest * scale + BORDER_PAD * 2. + VARIANT_GAP;
    let per_page = ((room / block).floor() as usize).max(1);
    let mut pages = Vec::new();
    for (page, group) in keyboards.chunks(per_page).enumerate() {
        // The header says what the page's first keyboard has chosen.
        let header = header_lines(&state_header(&sheet.options, &values_of(page * per_page), &name));
        let height = MARGIN * 2. + header_height(header.len()) + FOOTER_HEIGHT + group.len() as f64 * block;
        pages.push(Choices { header, keyboards: group.to_vec(), scale, height });
    }
    pages
}

fn write_choices(canvas: &mut Canvas, page: &Choices, footer: &str) {
    write_header(canvas, &page.header);
    let mut y = MARGIN + header_height(page.header.len());
    for (keys, bounds) in &page.keyboards {
        y += VARIANT_HEADER;
        let (at, _, height) = bordered(canvas, *bounds, page.scale, y);
        draw_keyboard(canvas, keys, at);
        y += height + VARIANT_GAP;
    }
    write_footer(canvas, footer, page.height);
}

/// The keys of the options as they are chosen, on one page.
pub fn layout_current(sheet: &LayoutSheet, stamp: &str) -> Document {
    let keys = visible_keys(&sheet.keys, &sheet.values);
    let bounds = bounds(&keys);
    if bounds.width == 0. || bounds.height == 0. {
        return Canvas::a4().finish();
    }
    let name = sanitize(&sheet.device_name);
    let fallback = match trim(&name) {
        "" => "Layout",
        name => name,
    };
    let header = header_lines(&state_header(&sheet.options, &sheet.values, fallback));
    let top = header_height(header.len());
    let room = MAX_HEIGHT - MARGIN * 2. - top - FOOTER_HEIGHT - BORDER_PAD * 2.;
    let scale = (USABLE_WIDTH / bounds.width).min(room / bounds.height);
    let height = MARGIN + top + border_height(bounds, scale) + FOOTER_HEIGHT + MARGIN;
    let mut canvas = Canvas::new(PAGE_WIDTH, height);
    write_header(&mut canvas, &header);
    let (at, ..) = bordered(&mut canvas, bounds, scale, MARGIN + top);
    draw_keyboard(&mut canvas, &keys, at);
    write_footer(&mut canvas, &footer_text(&sheet.device_name, stamp), height);
    canvas.finish()
}

/// A page or more for each layout option, with each of its choices.
pub fn layout_all(sheet: &LayoutSheet, stamp: &str) -> Document {
    let pages: Vec<Choices> = sheet.options.iter().flat_map(|option| choice_pages(sheet, option)).collect();
    let Some(first) = pages.first() else { return layout_current(sheet, stamp) };
    let footer = footer_text(&sheet.device_name, stamp);
    let mut canvas = Canvas::new(PAGE_WIDTH, first.height);
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            canvas.add_page(PAGE_WIDTH, page.height);
        }
        write_choices(&mut canvas, page, &footer);
    }
    canvas.finish()
}
