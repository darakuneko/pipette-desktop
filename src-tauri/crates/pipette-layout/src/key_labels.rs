// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the legends of a key or encoder go. Text is centered on its anchor
//! horizontally and vertically. The caller splits a label at newlines and
//! passes the number of parts; parts without an anchor are not drawn.

use crate::geometry::{KEY_ROUNDNESS, KEY_UNIT, encoder_face_shape, key_face_rect, key_label_font_size};
use crate::js;
use crate::rect_union::{Point, Rect};
use crate::types::KleKey;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelAnchor {
    pub x: f64,
    pub y: f64,
    pub font_size: f64,
}

/// The anchors of a plain key's label: one to three parts stacked, four as
/// top-left, top-right, bottom-left, bottom-right.
pub fn key_label_anchors(key: &KleKey, scale: f64, parts: usize) -> Vec<LabelAnchor> {
    let r = key_face_rect(key, scale);
    let font_size = key_label_font_size(scale);
    let parts = parts.min(4);
    (0..parts)
        .map(|i| {
            if parts == 4 {
                let across = if i % 2 == 0 { 0.25 } else { 0.75 };
                let down = if i / 2 == 0 { 0.33 } else { 0.67 };
                LabelAnchor { x: r.x + r.w * across, y: r.y + r.h * down, font_size: font_size * 0.85 }
            } else {
                LabelAnchor {
                    x: r.x + r.w / 2.0,
                    y: r.y + (r.h / (parts as f64 + 1.0)) * (i as f64 + 1.0),
                    font_size,
                }
            }
        })
        .collect()
}

/// The inner (tap) rectangle of a tap/hold key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaskRect {
    pub rect: Rect,
    pub corner: f64,
}

fn inner_rect(key: &KleKey, scale: f64) -> Rect {
    let r = key_face_rect(key, scale);
    let pad = 2.0 * scale;
    Rect {
        x: r.x + pad,
        y: r.y + r.h * 0.4 + pad,
        w: js::max(0.0, r.w - pad * 2.0),
        h: js::max(0.0, r.h * 0.6 - pad * 2.0),
    }
}

/// The inner rectangle of a tap/hold key; `None` when the key is too small to
/// draw one.
pub fn mask_inner_rect(key: &KleKey, scale: f64) -> Option<MaskRect> {
    let rect = inner_rect(key, scale);
    (rect.w > 0.0 && rect.h > 0.0)
        .then_some(MaskRect { rect, corner: KEY_UNIT * scale * KEY_ROUNDNESS * 0.8 })
}

/// The anchors of a tap/hold key's outer (hold) label: at most two parts,
/// side by side.
pub fn mask_outer_label_anchors(key: &KleKey, scale: f64, parts: usize) -> Vec<LabelAnchor> {
    let r = key_face_rect(key, scale);
    let y = r.y + r.h * 0.25;
    let font_size = key_label_font_size(scale) * 0.85;
    if parts >= 2 {
        [0.25, 0.75].into_iter().map(|across| LabelAnchor { x: r.x + r.w * across, y, font_size }).collect()
    } else {
        vec![LabelAnchor { x: r.x + r.w / 2.0, y, font_size }]
    }
}

/// The anchors of a tap/hold key's inner (tap) label: at most two parts,
/// stacked.
pub fn mask_inner_label_anchors(key: &KleKey, scale: f64, parts: usize) -> Vec<LabelAnchor> {
    let r = key_face_rect(key, scale);
    let inner = inner_rect(key, scale);
    let x = r.x + r.w / 2.0;
    let font_size = key_label_font_size(scale);
    if parts >= 2 {
        [0.3, 0.7]
            .into_iter()
            .map(|down| LabelAnchor { x, y: inner.y + inner.h * down, font_size: font_size * 0.7 })
            .collect()
    } else {
        vec![LabelAnchor { x, y: inner.y + inner.h / 2.0, font_size: font_size * 0.85 }]
    }
}

/// The anchors of a plain encoder label, stacked around the center.
pub fn encoder_label_anchors(key: &KleKey, scale: f64, parts: usize) -> Vec<LabelAnchor> {
    let circle = encoder_face_shape(key, scale);
    let font_size = key_label_font_size(scale);
    (0..parts)
        .map(|i| LabelAnchor {
            x: circle.cx,
            y: circle.cy + (i as f64 - (parts as f64 - 1.0) / 2.0) * (font_size + 2.0),
            font_size,
        })
        .collect()
}

/// The parts of an encoder showing a tap/hold keycode. The inner rectangle is
/// clipped to a circle of `clip_radius` around the encoder's center.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EncoderMask {
    pub center: Point,
    pub clip_radius: f64,
    pub inner: MaskRect,
    pub outer_label: LabelAnchor,
    pub inner_label: LabelAnchor,
}

pub fn encoder_mask(key: &KleKey, scale: f64) -> EncoderMask {
    let circle = encoder_face_shape(key, scale);
    let (cx, cy, r) = (circle.cx, circle.cy, circle.r);
    let w = r * 1.4;
    let h = r * 0.7;
    let rect = Rect { x: cx - w / 2.0, y: cy + r * 0.05, w, h };
    let font_size = key_label_font_size(scale);
    EncoderMask {
        center: (cx, cy),
        clip_radius: r - 1.0,
        inner: MaskRect { rect, corner: r * 0.2 },
        outer_label: LabelAnchor { x: cx, y: cy - r * 0.35, font_size: font_size * 0.85 },
        inner_label: LabelAnchor { x: cx, y: rect.y + rect.h / 2.0, font_size },
    }
}
