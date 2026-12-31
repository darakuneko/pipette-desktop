// SPDX-License-Identifier: GPL-2.0-or-later
//! Painting a scene in its current state. A frame resolves colours only:
//! shapes of upright keys are quads, and everything that needs work to build
//! comes from the cache.

use std::cell::OnceCell;
use std::collections::HashSet;

use gpui_kit::{App, Context, Path, Rgba, Window};
use pipette_layout::matrix_wires::{Axis, wire_stroke_width};
use pipette_layout::rect_union::Rect;

use super::cache::{Cache, KeyPaths, Legends};
use super::data::{KeyboardProps, Slot};
use super::draw::{Frame, Pen, path, rounded, segments};
use super::fill::{EncoderFlags, Fill, KeyFlags, KeyStyle, Part, encoder_style, key_style};
use super::flash::{FLASH_HOLD, flash_opacity};
use super::scene::{Face, Hit, KeyShape, Scene};
use super::view::KeyboardView;
use crate::theme::color::with_alpha;
use crate::theme::{ActivePalette as _, ColorScheme, Palette};

const TRANSPARENT: Rgba = Rgba { r: 0., g: 0., b: 0., a: 0. };
const DIMMED: f32 = 0.5;
const WIRES_OPACITY: f32 = 0.6;
/// The fill of the slot a dragged keycode is over.
const DROP_OPACITY: f32 = 0.3;
const SOURCE_DASHES: [f32; 2] = [4., 3.];

/// The palette a keyboard with these options is painted with.
pub(super) fn palette(props: &KeyboardProps, cx: &App) -> Palette {
    let mut palette = cx.palette();
    if props.options.simulated {
        palette = palette.simulated();
    }
    if props.options.picker {
        palette.key_bg_multi_selected = palette.picker_multi_selected();
    }
    palette
}

/// What one painting reads.
pub(super) struct Painter<'a> {
    pub(super) scene: &'a Scene,
    pub(super) cache: &'a Cache,
    pub(super) props: &'a KeyboardProps,
    pub(super) frame: Frame,
    pub(super) palette: Palette,
    pub(super) scheme: ColorScheme,
    /// The key under the pointer.
    pub(super) hover: Option<Hit>,
    /// The opacity of the changed-key flash, while it runs.
    pub(super) flash: Option<f32>,
}

/// The colours of a key in the state the props and the pointer give it.
fn style_of(
    props: &KeyboardProps,
    hover: Option<Hit>,
    shape: &KeyShape,
    scheme: ColorScheme,
    flashed: bool,
) -> KeyStyle {
    let marks = &props.marks;
    let slot = shape.slot;
    let is = |set: &HashSet<Slot>| slot.is_some_and(|slot| set.contains(&slot));
    let selected = slot.is_some() && marks.selected == slot;
    if shape.encoder {
        return encoder_style(&EncoderFlags {
            masked: shape.masked,
            selected,
            selected_mask_part: marks.selected_mask_part,
            remapped: is(&marks.remapped),
        });
    }
    let position = match slot {
        Some(Slot::Key(position)) => Some(position),
        _ => None,
    };
    let heat = marks.heatmap.as_deref().zip(position);
    let hovered = hover.filter(|hit| props.options.hover_mask_parts && Some(hit.slot) == slot);
    key_style(
        &KeyFlags {
            masked: shape.masked,
            pressed: is(&marks.pressed),
            selected,
            selected_mask_part: marks.selected_mask_part,
            selected_fill: props.options.selected_fill,
            multi_selected: is(&marks.multi_selected),
            highlighted: is(&marks.highlighted),
            ever_pressed: is(&marks.ever_pressed),
            flashed,
            remapped: is(&marks.remapped),
            hover: hovered.map(|hit| hit.part),
            heatmap_outer: heat.and_then(|(heat, pos)| heat.outer_fill(pos, scheme)),
            heatmap_inner: heat.and_then(|(heat, pos)| heat.inner_fill(pos, scheme)),
            custom: slot.and_then(|slot| marks.fills.get(&slot).copied()),
        },
        scheme,
    )
}

impl Painter<'_> {
    /// A face with its outline. An outline of width 0 is none.
    fn face(
        &self,
        shape: &KeyShape,
        paths: Option<&KeyPaths>,
        fill: Rgba,
        (width, color): (f32, Rgba),
        window: &mut Window,
    ) {
        match shape.face {
            Face::Rounded { rect, corner } if shape.rotation.is_none() => {
                rounded(&self.frame, rect, corner, fill, (width, color), window);
            }
            Face::Circle { cx, cy, r } => {
                let (cx, cy) = shape.place((cx, cy));
                let rect = Rect { x: cx - r, y: cy - r, w: r * 2., h: r * 2. };
                rounded(&self.frame, rect, r, fill, (width, color), window);
            }
            _ => {
                let Some(paths) = paths else { return };
                let cells = (&paths.face_fill, &paths.face_stroke);
                self.outlined(shape, &shape.face, cells, fill, (width, color), window);
            }
        }
    }

    fn inner(
        &self,
        shape: &KeyShape,
        paths: Option<&KeyPaths>,
        fill: Rgba,
        (width, color): (f32, Rgba),
        window: &mut Window,
    ) {
        let Some((rect, corner)) = shape.inner else { return };
        if shape.rotation.is_none() {
            rounded(&self.frame, rect, corner, fill, (width, color), window);
            return;
        }
        let Some(paths) = paths else { return };
        let cells = (&paths.inner_fill, &paths.inner_stroke);
        self.outlined(shape, &Face::Rounded { rect, corner }, cells, fill, (width, color), window);
    }

    /// A turned or stepped face as paths, built on first use.
    fn outlined(
        &self,
        shape: &KeyShape,
        face: &Face,
        (fills, strokes): (&OnceCell<Option<Path>>, &[OnceCell<Option<Path>>; 2]),
        fill: Rgba,
        (width, color): (f32, Rgba),
        window: &mut Window,
    ) {
        let build = |pen| path(&self.frame, &segments(face), shape.rotation, pen);
        if fill.a > 0.
            && let Some(path) = fills.get_or_init(|| build(Pen::Fill))
        {
            window.paint_path(path.clone(), fill);
        }
        let wide = width > 1.;
        if width > 0.
            && let Some(stroke) = strokes.get(usize::from(wide))
            && let Some(path) = stroke.get_or_init(|| build(Pen::Stroke(if wide { 2. } else { 1. })))
        {
            window.paint_path(path.clone(), color);
        }
    }

    fn key(&self, index: usize, shape: &KeyShape, window: &mut Window, cx: &App) {
        let marks = &self.props.marks;
        let flash = self.flash.filter(|_| {
            marks.flash.as_ref().zip(shape.slot).is_some_and(|(flash, slot)| flash.slots.contains(&slot))
        });
        let mut style = style_of(self.props, self.hover, shape, self.scheme, flash.is_some());
        let options = &self.props.options;
        // The picker keyboard fills the key under the pointer over any state.
        let picked = options.picker
            && !options.read_only
            && self.hover.is_some_and(|hit| hit.shape == index)
            && matches!(shape.face, Face::Rounded { .. });
        if picked {
            style.fill = Fill::Hover;
        }
        let strength = if shape.slot.is_some_and(|slot| marks.dimmed.contains(&slot)) { DIMMED } else { 1. };
        let dim = |color: Rgba| with_alpha(color, strength);
        let paths = self.cache.paths(index);
        let palette = &self.palette;

        let outline = (style.outline.width(), dim(style.outline.color(palette)));
        self.face(shape, paths, dim(style.fill.color(palette)), outline, window);
        if let Some(opacity) = flash {
            // Over the fill, under the inner rectangle and the legends; the
            // outline is redrawn on top of it.
            let overlay = with_alpha(dim(Fill::Selected.color(palette)), opacity);
            self.face(shape, paths, overlay, (0., TRANSPARENT), window);
            self.face(shape, paths, TRANSPARENT, outline, window);
        }
        let inner_outline = (style.inner_outline.width(), dim(style.inner_outline.color(palette)));
        self.inner(shape, paths, dim(style.inner_fill.color(palette)), inner_outline, window);

        let tone = |part: Part| {
            let tone = match part {
                Part::Outer => style.label,
                Part::Inner => style.inner_label,
            };
            dim(tone.color(palette))
        };
        match self.cache.legends(index) {
            Some(Legends::Upright(lines)) => {
                for (line, part) in lines {
                    line.paint(self.frame.origin, tone(*part), window);
                }
            }
            Some(Legends::Turned(pictures)) => {
                for (picture, part) in pictures {
                    picture.paint(self.frame.origin, tone(*part), window, cx);
                }
            }
            None => {}
        }
    }

    /// The keys in order, the selected one last so that its outline is whole.
    pub(super) fn keys(&self, window: &mut Window, cx: &App) {
        let selected = self.props.marks.selected;
        let on_top = |shape: &KeyShape| shape.slot.is_some() && shape.slot == selected;
        for pass in [false, true] {
            for (index, shape) in self.scene.shapes.iter().enumerate() {
                if on_top(shape) == pass {
                    self.key(index, shape, window, cx);
                }
            }
        }
    }

    /// Marks the dragged key (dashed outline) and the one a release would
    /// swap it with (light fill).
    pub(super) fn drag(&self, source: usize, target: Option<usize>, window: &mut Window) {
        let color = self.palette.key_bg_active;
        let mut outline = |shape: &KeyShape, solid: bool| {
            let outline = segments(&shape.face);
            let pen = if solid { Pen::Stroke(2.) } else { Pen::Dashed(2., &SOURCE_DASHES) };
            if solid && let Some(fill) = path(&self.frame, &outline, shape.rotation, Pen::Fill) {
                window.paint_path(fill, with_alpha(color, DROP_OPACITY));
            }
            if let Some(stroke) = path(&self.frame, &outline, shape.rotation, pen) {
                window.paint_path(stroke, color);
            }
        };
        let shapes = &self.scene.shapes;
        if let Some(shape) = shapes.get(source) {
            outline(shape, false);
        }
        let slot = |index: usize| shapes.get(index).and_then(|shape| shape.slot);
        if let Some(target) = target.filter(|&target| slot(target) != slot(source))
            && let Some(shape) = shapes.get(target)
        {
            outline(shape, true);
        }
    }

    /// The keyboard focus ring around the key the cursor is on.
    pub(super) fn ring(&self, shape: usize, window: &mut Window) {
        let Some(shape) = self.scene.shapes.get(shape) else { return };
        let color = self.palette.accent;
        if let Some(ring) = path(&self.frame, &segments(&shape.ring), shape.rotation, Pen::Stroke(2.)) {
            window.paint_path(ring, color);
        }
    }

    /// The matrix wire overlay: the wires, a node on each key, the numbers.
    pub(super) fn wires(&self, window: &mut Window) {
        let Some(wires) = &self.scene.wires else { return };
        let faded = |color| with_alpha(color, WIRES_OPACITY);
        let color = |axis| match axis {
            Axis::Row => faded(self.palette.wire_row),
            Axis::Col => faded(self.palette.wire_col),
        };
        for (i, wire) in wires.wires.iter().enumerate() {
            if let Some(line) = self.cache.wire_path(i) {
                window.paint_path(line.clone(), color(wire.axis));
            }
        }
        let width = wire_stroke_width(self.scene.scale);
        let radius = Cache::node_radius(self.scene);
        let node = faded(self.palette.content_secondary);
        for &(x, y) in &wires.nodes {
            let rect = Rect { x: x - radius, y: y - radius, w: radius * 2., h: radius * 2. };
            rounded(&self.frame, rect, radius, TRANSPARENT, (width as f32, node), window);
        }
        for (i, wire) in wires.wires.iter().enumerate() {
            for label in self.cache.wire_labels(i) {
                label.paint(self.frame.origin, color(wire.axis), window);
            }
        }
    }
}

impl KeyboardView {
    /// The colours `slot` is painted with, without the changed-key flash and
    /// the dimming.
    pub fn style_of(&self, slot: Slot, cx: &App) -> Option<KeyStyle> {
        let shape = self.scene.shapes.get(self.scene.find(slot)?)?;
        let flashed = self.props.marks.flash.as_ref().is_some_and(|flash| {
            let elapsed = cx.background_executor().now().saturating_duration_since(flash.started_at);
            flash.slots.contains(&slot) && flash_opacity(elapsed).is_some()
        });
        Some(style_of(&self.props, self.pointer.hover_hit(), shape, cx.color_scheme(), flashed))
    }

    /// Paints the frame from the caches `Cache::prepare` filled.
    pub(super) fn paint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paints += 1;
        let now = cx.background_executor().now();
        let flash = self.props.marks.flash.as_ref().and_then(|flash| {
            let elapsed = now.saturating_duration_since(flash.started_at);
            let opacity = flash_opacity(elapsed)?;
            // The hold needs no frames; the fade needs every one.
            if elapsed >= FLASH_HOLD {
                window.request_animation_frame();
            }
            Some(opacity)
        });
        let painter = Painter {
            scene: &self.scene,
            cache: &self.cache,
            props: &self.props,
            frame: self.frame(self.area.origin),
            palette: palette(&self.props, cx),
            scheme: cx.color_scheme(),
            hover: self.pointer.hover_hit(),
            flash,
        };
        painter.keys(window, cx);
        if let Some((source, target)) = self.pointer.dragged_shapes() {
            painter.drag(source, target, window);
        }
        painter.wires(window);
        let ringed = self.takes_keys() && self.focus.is_focused(window) && window.last_input_was_keyboard();
        if ringed && let Some(at) = self.cursor_at() {
            painter.ring(at, window);
        }
    }
}
