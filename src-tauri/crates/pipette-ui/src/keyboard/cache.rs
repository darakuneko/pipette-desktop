// SPDX-License-Identifier: GPL-2.0-or-later
//! What painting a scene needs, built once: shaped legends for a scene at one
//! zoom, and the paths of turned and stepped keys for one place in the
//! window.

use std::cell::OnceCell;

use gpui_kit::{App, Path, Pixels, Point, SharedString, Window, point, px};
use pipette_layout::geometry::Rotation;
use pipette_layout::matrix_wires::{wire_node_radius, wire_stroke_width};

use super::draw::{Frame, polyline};
use super::fill::Part;
use super::labels::LabelRun;
use super::scene::{KeyShape, Scene};
use super::text::{ShapedText, Shaper, TurnedText};

/// The legends of one key.
pub(super) enum Legends {
    Upright(Vec<(ShapedText, Part)>),
    /// One picture per line.
    Turned(Vec<(TurnedText, Part)>),
}

/// The paths of one key that cannot be drawn as quads, each built when it is
/// first painted.
#[derive(Default)]
pub(super) struct KeyPaths {
    pub(super) face_fill: OnceCell<Option<Path>>,
    /// The outline at 1 and 2 design pixels.
    pub(super) face_stroke: [OnceCell<Option<Path>>; 2],
    pub(super) inner_fill: OnceCell<Option<Path>>,
    pub(super) inner_stroke: [OnceCell<Option<Path>>; 2],
}

#[derive(Default)]
pub(super) struct Cache {
    /// The scene revision, zoom and font the legends were built for.
    legends_for: Option<(u64, u32, SharedString)>,
    legends: Vec<Legends>,
    wire_labels: Vec<Vec<ShapedText>>,
    /// The scene revision, zoom and widget origin the paths were built for.
    paths_for: Option<(u64, u32, Point<Pixels>)>,
    paths: Vec<KeyPaths>,
    wire_paths: Vec<Option<Path>>,
    pub(super) legend_builds: u64,
    pub(super) path_builds: u64,
}

impl Cache {
    pub(super) fn prepare(
        &mut self,
        scene: &Scene,
        revision: u64,
        frame: Frame,
        family: SharedString,
        window: &mut Window,
        _cx: &mut App,
    ) {
        let legends_for = (revision, frame.zoom.to_bits(), family.clone());
        if self.legends_for.as_ref() != Some(&legends_for) {
            self.legends_for = Some(legends_for);
            self.build_legends(scene, frame, &family, window);
            self.legend_builds += 1;
        }
        let paths_for = (revision, frame.zoom.to_bits(), frame.origin);
        if self.paths_for != Some(paths_for) {
            self.paths_for = Some(paths_for);
            self.paths.clear();
            self.paths.resize_with(scene.shapes.len(), KeyPaths::default);
            let width = scene.wires.as_ref().map_or(0., |_| wire_stroke_width(scene.scale) as f32);
            self.wire_paths = scene
                .wires
                .iter()
                .flat_map(|wires| &wires.wires)
                .map(|wire| polyline(&frame, &wire.points, width))
                .collect();
            self.path_builds += 1;
        }
    }

    fn build_legends(&mut self, scene: &Scene, frame: Frame, family: &SharedString, window: &mut Window) {
        let shaper = Shaper::new(family.clone());
        // Positions relative to the widget, so that moving it reshapes nothing.
        let local = Frame { origin: point(px(0.), px(0.)), ..frame };
        let upright = |run: &LabelRun, window: &mut Window| {
            let size = local.length(run.size);
            shaper.line(&run.text, size, local.offset((run.x, run.y)), window)
        };
        self.legends = scene
            .shapes
            .iter()
            .map(|shape| match shape.rotation {
                None => Legends::Upright(
                    shape.labels.iter().map(|run| (upright(run, window), run.part)).collect(),
                ),
                Some(rotation) => {
                    Legends::Turned(turned(shape, rotation, &local, family, |run| upright(run, window)))
                }
            })
            .collect();
        self.wire_labels = scene
            .wires
            .iter()
            .flat_map(|wires| &wires.wires)
            .map(|wire| wire.labels.iter().map(|run| upright(run, window)).collect())
            .collect();
    }

    pub(super) fn legends(&self, shape: usize) -> Option<&Legends> {
        self.legends.get(shape)
    }

    pub(super) fn paths(&self, shape: usize) -> Option<&KeyPaths> {
        self.paths.get(shape)
    }

    pub(super) fn wire_path(&self, wire: usize) -> Option<&Path> {
        self.wire_paths.get(wire)?.as_ref()
    }

    pub(super) fn wire_labels(&self, wire: usize) -> &[ShapedText] {
        self.wire_labels.get(wire).map_or(&[], Vec::as_slice)
    }

    pub(super) fn node_radius(scene: &Scene) -> f64 {
        wire_node_radius(scene.scale)
    }
}

/// The pictures of a turned key's legends.
fn turned(
    shape: &KeyShape,
    rotation: Rotation,
    local: &Frame,
    family: &str,
    mut shape_line: impl FnMut(&LabelRun) -> ShapedText,
) -> Vec<(TurnedText, Part)> {
    shape
        .labels
        .iter()
        .map(|run| {
            let width = f64::from((shape_line(run).width() / local.zoom).as_f32());
            let center = local.offset(rotation.apply((run.x, run.y)));
            let size = (run.size, width);
            let picture = TurnedText::new(family, &run.text, size, rotation.degrees, center, local.zoom);
            (picture, run.part)
        })
        .collect()
}
