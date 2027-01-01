// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the lines of a legend go on a key, a tap/hold key and an encoder.
//! Legends are never shrunk or cut to the key's width: a long one overflows,
//! and lines without a slot are dropped.

use gpui_kit::SharedString;
use pipette_layout::geometry::{Circle, KEY_ROUNDNESS, KEY_UNIT, key_label_font_size};
use pipette_layout::rect_union::Rect;

use super::fill::Part;
use super::legend::KeyLegend;

/// One line of a legend, centred on (`x`, `y`) in the key's own unrotated
/// coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelRun {
    pub text: SharedString,
    pub x: f64,
    pub y: f64,
    /// The font size in design pixels.
    pub size: f64,
    pub part: Part,
}

fn run(text: &str, x: f64, y: f64, size: f64, part: Part) -> LabelRun {
    LabelRun { text: text.to_owned().into(), x, y, size, part }
}

/// The lines of a legend that have a slot, at most `limit`.
fn lines(text: &str, limit: usize) -> Vec<&str> {
    text.split('\n').take(limit).collect()
}

/// The inner rectangle of a tap/hold key with face `face`, and its corner
/// radius; `None` when the key is too small to have one.
pub fn mask_inner_rect(face: Rect, scale: f64) -> Option<(Rect, f64)> {
    let pad = 2. * scale;
    let rect = Rect {
        x: face.x + pad,
        y: face.y + face.h * 0.4 + pad,
        w: (face.w - pad * 2.).max(0.),
        h: (face.h * 0.6 - pad * 2.).max(0.),
    };
    (rect.w > 0. && rect.h > 0.).then_some((rect, KEY_UNIT * scale * KEY_ROUNDNESS * 0.8))
}

/// The labels of a key with face `face`. One line is centred, two and three
/// are spread evenly, four take the quadrants. A tap/hold key shows up to two
/// parts side by side above and two lines below.
pub fn key_labels(legend: &KeyLegend, face: Rect, scale: f64) -> Vec<LabelRun> {
    let Rect { x, y, w, h } = face;
    let font = key_label_font_size(scale);
    let mut runs = Vec::new();
    if legend.masked {
        let outer = lines(&legend.outer, 2);
        for (i, text) in outer.iter().enumerate() {
            let at = match (outer.len(), i) {
                (2, 0) => 0.25,
                (2, _) => 0.75,
                _ => 0.5,
            };
            runs.push(run(text, x + w * at, y + h * 0.25, font * 0.85, Part::Outer));
        }
        let pad = 2. * scale;
        let top = y + h * 0.4 + pad;
        let height = (h * 0.6 - pad * 2.).max(0.);
        let inner = lines(&legend.inner, 2);
        if let [shifted, base] = inner[..] {
            runs.push(run(shifted, x + w / 2., top + height * 0.3, font * 0.7, Part::Inner));
            runs.push(run(base, x + w / 2., top + height * 0.7, font * 0.7, Part::Inner));
        } else if let Some(text) = inner.first() {
            runs.push(run(text, x + w / 2., top + height / 2., font * 0.85, Part::Inner));
        }
    } else {
        let all = lines(&legend.outer, 4);
        for (i, text) in all.iter().enumerate() {
            if all.len() == 4 {
                let at_x = if i % 2 == 0 { 0.25 } else { 0.75 };
                let at_y = if i / 2 == 0 { 0.33 } else { 0.67 };
                runs.push(run(text, x + w * at_x, y + h * at_y, font * 0.85, Part::Outer));
            } else {
                let at_y = y + (h / (all.len() + 1) as f64) * (i + 1) as f64;
                runs.push(run(text, x + w / 2., at_y, font, Part::Outer));
            }
        }
    }
    runs.retain(|run| !run.text.is_empty());
    runs
}

/// The inner rectangle of a tap/hold encoder direction.
pub fn encoder_inner_rect(circle: Circle) -> (Rect, f64) {
    let Circle { cx, cy, r } = circle;
    let (w, h) = (r * 1.4, r * 0.7);
    (Rect { x: cx - w / 2., y: cy + r * 0.05, w, h }, r * 0.2)
}

/// The labels of an encoder direction.
pub fn encoder_labels(legend: &KeyLegend, circle: Circle, scale: f64) -> Vec<LabelRun> {
    let Circle { cx, cy, r } = circle;
    let font = key_label_font_size(scale);
    let mut runs = Vec::new();
    if legend.masked {
        let (inner, _) = encoder_inner_rect(circle);
        runs.push(run(&legend.outer, cx, cy - r * 0.35, font * 0.85, Part::Outer));
        runs.push(run(&legend.inner, cx, inner.y + inner.h / 2., font, Part::Inner));
    } else {
        let count = legend.outer.split('\n').count();
        for (i, text) in legend.outer.split('\n').enumerate() {
            let offset = (i as f64 - (count - 1) as f64 / 2.) * (font + 2.);
            runs.push(run(text, cx, cy + offset, font, Part::Outer));
        }
    }
    runs.retain(|run| !run.text.is_empty());
    runs
}
