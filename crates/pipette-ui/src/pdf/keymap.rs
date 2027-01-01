// SPDX-License-Identifier: GPL-2.0-or-later
//! The keymap export: a page for each layer with its keys and encoders, then
//! the pages of the entries.

use pipette_layout::{KleKey, filter_visible_keys, reposition_layout_keys};

use super::canvas::{Align, Canvas, Document, Font, Style};
use super::keys::{
    BORDER_PAD, FOOTER_HEIGHT, MARGIN, PAGE_WIDTH, Placing, SPACING, USABLE_WIDTH, bordered, bounds,
    encoder_shape, footer_text, key_shape, sanitize, trim, turned,
};
use super::sheet::KeymapSheet;
use super::summary;

const LAYER_HEADER: f64 = 7.;
/// The caps of the label sizes: in points, and in the size of a unit.
const MASKED_LABEL: (f64, f64) = (18., 0.55);
const NORMAL_LABEL: (f64, f64) = (20., 0.65);
const ENCODER_DIRECTION: (f64, f64) = (14., 0.45);
const ENCODER_LABEL: (f64, f64) = (16., 0.5);

/// The largest size up to `max`, in steps of half a point, at which `text` is
/// no wider than `width`.
fn fit(canvas: &mut Canvas, text: &str, width: f64, max: f64) -> f64 {
    let mut size = max;
    while size > 4. {
        canvas.set_font_size(size);
        if canvas.text_width(text) <= width {
            return size;
        }
        size -= 0.5;
    }
    4.
}

/// Writes `text` centred on `(x, y)`, as large as `width` and `cap` allow.
fn label(canvas: &mut Canvas, text: &str, x: f64, y: f64, width: f64, cap: (f64, f64), scale: f64) {
    let size = fit(canvas, text, width, cap.0.min(scale * cap.1));
    canvas.set_font_size(size);
    canvas.text(text, x, y, Align::Center, true);
}

/// The label of a key that may have no character the font can write.
fn key_label(raw: &str, qmk_id: &str) -> String {
    let sanitized = sanitize(raw);
    if !trim(&sanitized).is_empty() {
        return sanitized;
    }
    if raw.is_empty() {
        return String::new();
    }
    qmk_id.strip_prefix("KC_").unwrap_or(qmk_id).to_owned()
}

/// `label` without a `(kc)` at its end and the newline before it.
fn without_placeholder(label: &str) -> &str {
    label.strip_suffix("(kc)").map_or(label, |rest| rest.strip_suffix('\n').unwrap_or(rest))
}

fn draw_key(canvas: &mut Canvas, sheet: &KeymapSheet, key: &KleKey, layer: u32, at: Placing) {
    let table = &sheet.table;
    turned(canvas, key, at, |canvas| {
        let corner = at.scale * super::keys::ROUNDNESS;
        let face = key_shape(canvas, key, at);
        let qmk_id = table.serialize(sheet.key_code(layer, key));
        let name = table.keycode_label(&qmk_id);
        let middle = face.x + face.w / 2.;
        if table.is_mask(&qmk_id) {
            // The modifier above, the key it holds in a box below.
            let pad = at.scale * 0.05;
            let inner_x = face.x + pad;
            let inner_y = face.y + face.h * 0.4 + pad;
            let inner_w = (face.w - pad * 2.).max(0.);
            let inner_h = (face.h * 0.6 - pad * 2.).max(0.);
            let inner_corner = corner * 0.8;
            canvas.set_fill_gray(240);
            canvas.rounded_rect(inner_x, inner_y, inner_w, inner_h, inner_corner, Style::FillStroke);
            let outer =
                table.find_outer_keycode(&qmk_id).map_or(name.as_str(), |kc| without_placeholder(&kc.label));
            let outer = sanitize(outer);
            let size = fit(canvas, &outer, face.w * 0.9, MASKED_LABEL.0.min(at.scale * MASKED_LABEL.1));
            canvas.set_font_size(size);
            canvas.set_text_gray(0);
            canvas.text(&outer, middle, face.y + face.h * 0.22, Align::Center, true);
            let inner = table.find_inner_keycode(&qmk_id).map_or("", |kc| &*kc.label);
            let inner = sanitize(inner);
            if !inner.is_empty() {
                let y = inner_y + inner_h / 2.;
                label(canvas, &inner, middle, y, inner_w * 0.9, MASKED_LABEL, at.scale);
            }
        } else {
            let mut lines: Vec<String> = name.split('\n').map(sanitize).collect();
            if !lines.iter().any(|line| !trim(line).is_empty()) {
                lines = vec![key_label(&name, &qmk_id)];
            }
            canvas.set_text_gray(0);
            let count = lines.len() as f64;
            for (i, line) in lines.iter().enumerate() {
                let y = face.y + face.h / (count + 1.) * (i as f64 + 1.);
                label(canvas, line, middle, y, face.w * 0.9, NORMAL_LABEL, at.scale);
            }
        }
    });
}

fn draw_encoder(canvas: &mut Canvas, sheet: &KeymapSheet, key: &KleKey, layer: u32, at: Placing) {
    let table = &sheet.table;
    turned(canvas, key, at, |canvas| {
        let (cx, cy, r) = encoder_shape(canvas, key, at);
        let qmk_id = table.serialize(sheet.encoder_code(layer, key));
        let name = key_label(&table.keycode_label(&qmk_id), &qmk_id);
        let direction = if key.encoder_pos().is_some_and(|pos| pos.direction == 0) { "CW" } else { "CCW" };
        canvas.set_text_gray(0);
        label(canvas, direction, cx, cy - r * 0.3, r * 1.6, ENCODER_DIRECTION, at.scale);
        label(canvas, &name, cx, cy + r * 0.3, r * 1.6, ENCODER_LABEL, at.scale);
    });
}

/// Writes the footer on every page.
fn footers(canvas: &mut Canvas, text: &str) {
    for page in 0..canvas.pages() {
        canvas.set_page(page);
        canvas.set_font(Font::Normal);
        canvas.set_font_size(7.);
        canvas.set_text_gray(150);
        let height = canvas.laid_out_height();
        canvas.text(text, PAGE_WIDTH / 2., height - MARGIN, Align::Center, false);
    }
}

/// The keymap of `sheet`, exported at `stamp`.
pub fn keymap(sheet: &KeymapSheet, stamp: &str) -> Document {
    let keys = reposition_layout_keys(&sheet.keys, &sheet.options);
    let visible = filter_visible_keys(&keys, &sheet.options);
    let bounds = bounds(&visible);
    let footer = footer_text(&sheet.device_name, stamp);
    if bounds.width == 0. || bounds.height == 0. {
        let mut canvas = Canvas::a4();
        summary::append(&mut canvas, sheet);
        footers(&mut canvas, &footer);
        return canvas.finish();
    }
    // The keyboard fills the page's width, on a page no higher than it is
    // wide.
    let room = PAGE_WIDTH - MARGIN * 2. - LAYER_HEADER - FOOTER_HEIGHT - BORDER_PAD * 2.;
    let scale = (USABLE_WIDTH / bounds.width).min(room / bounds.height);
    let border_height = bounds.height * scale - scale * SPACING + BORDER_PAD * 2.;
    let border_x = (PAGE_WIDTH - (bounds.width * scale - scale * SPACING + BORDER_PAD * 2.)) / 2.;
    let border_y = MARGIN + LAYER_HEADER;
    let height = MARGIN + LAYER_HEADER + border_height + FOOTER_HEIGHT + MARGIN;
    let mut canvas = Canvas::new(PAGE_WIDTH, height);
    for layer in 0..sheet.layers {
        if layer > 0 {
            canvas.add_page(PAGE_WIDTH, height);
        }
        canvas.set_font(Font::Bold);
        canvas.set_font_size(12.);
        canvas.set_text_gray(0);
        canvas.text(&format!("Layer {layer}"), border_x, MARGIN + 5., Align::Left, false);
        let (at, ..) = bordered(&mut canvas, bounds, scale, border_y);
        canvas.set_font(Font::Normal);
        for key in visible.iter().filter(|key| !key.is_encoder()) {
            draw_key(&mut canvas, sheet, key, layer, at);
        }
        for key in visible.iter().filter(|key| key.is_encoder()) {
            draw_encoder(&mut canvas, sheet, key, layer, at);
        }
    }
    summary::append(&mut canvas, sheet);
    footers(&mut canvas, &footer);
    canvas.finish()
}
