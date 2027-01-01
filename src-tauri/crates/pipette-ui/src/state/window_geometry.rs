// SPDX-License-Identifier: GPL-2.0-or-later
//! What compact mode, the aspect ratio and the minimum size do to the window
//! (`src-tauri/src/window_ops/compact.rs` and `geometry.rs`), as decisions
//! over a [`WindowPort`]. The caller reads the window (its bounds and the
//! display they are on) and runs the animation's ticks. The tests replay the
//! window calls recorded for the Tauri app
//! (`src-tauri/crates/pipette-ui/tests/fixtures/window/ops.json`).
//!
//! Bounds are the window's outer bounds in logical pixels; `frame` is the
//! outer size less the content size.

use super::window_state::{Display, MIN_SIZE, Rect, Size, clamp_bounds_to_work_area, effective_min_size};

/// `Math.max` of two numbers that are not NaN.
fn js_max(a: f64, b: f64) -> f64 {
    a.max(b)
}

/// The range of the view-only window's opacity, and what a value that is not
/// a number stands for (`pipette-settings.ts`).
pub const OPACITY_MIN: f64 = 0.5;
pub const OPACITY_MAX: f64 = 1.0;

/// `clampViewOnlyOpacity`.
pub fn clamp_view_only_opacity(opacity: f64) -> f64 {
    if opacity.is_nan() { OPACITY_MAX } else { opacity.clamp(OPACITY_MIN, OPACITY_MAX) }
}

/// The constraints as last applied. `min_size` is None until one is known:
/// the window's opening one is read from main_window.rs when the state is
/// first needed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Geometry {
    pub min_size: Option<Size>,
    pub aspect_ratio: Option<f64>,
}

/// One set of geometry hints, in logical pixels: what `Geometry` applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hints {
    /// The minimum width and height, or None for a set without one.
    pub min_size: Option<(i32, i32)>,
    /// Both the minimum and the maximum aspect ratio (width / height), with
    /// a base size of 0 × 0.
    pub aspect: Option<f64>,
}

impl Hints {
    /// The GDK flags of the set, by name: `MIN_SIZE`, then `BASE_SIZE` and
    /// `ASPECT` together.
    #[cfg(test)]
    pub fn mask(&self) -> Vec<&'static str> {
        let mut mask = Vec::new();
        if self.min_size.is_some() {
            mask.push("MIN_SIZE");
        }
        if self.aspect.is_some() {
            mask.extend(["BASE_SIZE", "ASPECT"]);
        }
        mask
    }
}

/// The hints for `geometry`. A minimum size becomes whole pixels (an integer
/// conversion that drops the fraction); every minimum size the app applies is at least 1.
pub fn hints(geometry: &Geometry) -> Hints {
    Hints {
        min_size: geometry.min_size.map(|size| (size.width as i32, size.height as i32)),
        aspect: geometry.aspect_ratio,
    }
}

/// What a change of the geometry was, for the window's log and its tests:
/// the hints applied are the whole set either way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    MinSize(Size),
    /// An aspect ratio, and the frame it leaves out; None releases it.
    AspectRatio(Option<(f64, Size)>),
}

/// Where the hints go.
pub trait ApplyHints {
    fn apply_hints(&self, hints: Hints, change: Change) -> Result<(), String>;
}

impl Geometry {
    /// Applies `min_size` unless it is the one applied last. Kept as the last one
    /// only when it applied, so a failure is tried again.
    pub fn apply_min_size_if_changed(
        &mut self,
        target: &dyn ApplyHints,
        min_size: Size,
    ) -> Result<(), String> {
        if self.min_size == Some(min_size) {
            return Ok(());
        }
        let next = Geometry { min_size: Some(min_size), ..*self };
        target.apply_hints(hints(&next), Change::MinSize(min_size))?;
        *self = next;
        Ok(())
    }

    /// Sets the aspect ratio to `ratio` with `frame` left out, or releases
    /// it when `ratio <= 0`, as the WINDOW_SET_ASPECT_RATIO handler does.
    /// Applied every time, even when it does not change.
    pub fn set_aspect_ratio(&mut self, target: &dyn ApplyHints, ratio: f64, frame: Size) {
        let aspect = (ratio > 0.0).then_some((ratio, frame));
        let next = Geometry { aspect_ratio: aspect.map(|(ratio, _)| ratio), ..*self };
        match target.apply_hints(hints(&next), Change::AspectRatio(aspect)) {
            Ok(()) => *self = next,
            Err(err) => log::error!("[window] failed to set the aspect ratio: {err}"),
        }
    }
}

/// The minimum size while compact mode is on.
pub const COMPACT_MIN_SIZE: Size = Size { width: 300.0, height: 100.0 };

/// How long the animations into and out of compact mode take, and the time
/// between their steps.
pub const ENTER_MS: f64 = 200.0;
pub const LEAVE_MS: f64 = 300.0;
pub const STEP_MS: u64 = 16;

/// What the decisions do to the window.
pub trait WindowPort: ApplyHints {
    fn set_bounds(&self, bounds: Rect);
    fn is_destroyed(&self) -> bool;
}

/// `Math.round`: halves round up, toward +∞.
pub fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// One run of the bounds animation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Animation {
    generation: u64,
    from: Rect,
    to: Rect,
    steps: u32,
    step: u32,
    finish: Finish,
}

/// What a completed animation does last.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Finish {
    Nothing,
    /// Leaving compact mode: the window's minimum size again, and no normal
    /// size kept.
    Leave {
        min_size: Size,
    },
}

/// After a step: more to come, or done (`completed` false when a later
/// animation or the window's end cut it short).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tick {
    Continue,
    Done { completed: bool },
}

/// What leaving compact mode answers and whether it animates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leave {
    /// The size before leaving, the handler's answer.
    pub size: Size,
    /// The animation to run to the end before answering.
    pub animation: Option<Animation>,
}

/// The state the handlers share for the one window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controller {
    pub geometry: Geometry,
    /// The size the window had before compact mode, while compact mode is
    /// on.
    normal_size: Option<Size>,
    /// Bumped by each animation that starts; an older one stops at its next
    /// step.
    generation: u64,
    /// While an animation runs, and after leaving compact mode until the
    /// next aspect ratio arrives, the window's own hints leave the aspect
    /// ratio out ([`Controller::window_hints`]).
    animating: bool,
    aspect_held: bool,
}

/// The minimum size the work area of `display` allows; the nominal one
/// without a display.
pub fn min_size_for(display: Option<&Display>) -> Size {
    display.map_or(MIN_SIZE, |display| {
        effective_min_size(display.work_area.size(), MIN_SIZE.width, MIN_SIZE.height)
    })
}

fn clamp_to(bounds: Rect, display: Option<&Display>) -> Rect {
    display.map_or(bounds, |display| clamp_bounds_to_work_area(bounds, display.work_area))
}

/// The bounds saved when the window closes: its normal size while compact
/// mode is on, at the position it is at.
pub fn bounds_to_save(bounds: Rect, normal_size: Option<Size>) -> Rect {
    match normal_size {
        Some(size) => Rect { width: size.width, height: size.height, ..bounds },
        None => bounds,
    }
}

impl Controller {
    pub fn new(min_size: Option<Size>) -> Self {
        Self { geometry: Geometry { min_size, aspect_ratio: None }, ..Self::default() }
    }

    pub fn normal_size(&self) -> Option<Size> {
        self.normal_size
    }

    /// Whether compact mode is on, so it owns the minimum size and bounds.
    pub fn in_compact_mode(&self) -> bool {
        self.normal_size.is_some()
    }

    /// The geometry hints the window gets now: those of `geometry`, without
    /// the aspect ratio while an animation runs or since compact mode was
    /// left. GTK constrains the app's own resizes to the aspect ratio
    /// (Chromium leaves it to the window manager, which applies it to the
    /// user's resizes only), so with it the animation and the size it ends
    /// at would be bent to the ratio; the renderer releases the ratio only
    /// once leaving has answered.
    pub fn window_hints(&self) -> Hints {
        let hints = hints(&self.geometry);
        if self.animating || self.aspect_held { Hints { aspect: None, ..hints } } else { hints }
    }

    /// Sets or releases the aspect ratio (`Geometry::set_aspect_ratio`); the
    /// window takes it again after leaving compact mode.
    pub fn set_aspect_ratio(&mut self, port: &dyn WindowPort, ratio: f64, frame: Size) {
        self.aspect_held = false;
        self.geometry.set_aspect_ratio(port, ratio, frame);
    }

    fn animate(&mut self, from: Rect, to: Rect, duration: f64, finish: Finish) -> Animation {
        self.animating = true;
        self.generation += 1;
        let steps = js_max(1.0, js_round(duration / STEP_MS as f64)) as u32;
        Animation { generation: self.generation, from, to, steps, step: 0, finish }
    }

    /// Enters compact mode, or resizes it when it is on already: the first
    /// time it keeps the normal size and sets the compact minimum size;
    /// a `compact_size` with a positive width and height (the content size)
    /// is animated to, centred on the window, at least the compact minimum.
    /// The caller runs the first step at once.
    pub fn enter(
        &mut self,
        port: &dyn WindowPort,
        bounds: Rect,
        frame: Size,
        compact_size: Option<Size>,
    ) -> Option<Animation> {
        if self.normal_size.is_none() {
            self.normal_size = Some(bounds.size());
            self.apply_min_size(port, COMPACT_MIN_SIZE);
        }
        let size = compact_size.filter(|size| size.width > 0.0 && size.height > 0.0)?;
        let width = js_max(size.width + frame.width, COMPACT_MIN_SIZE.width);
        let height = js_max(size.height + frame.height, COMPACT_MIN_SIZE.height);
        let to = Rect {
            x: bounds.x + js_round((bounds.width - width) / 2.0),
            y: bounds.y + js_round((bounds.height - height) / 2.0),
            width,
            height,
        };
        Some(self.animate(bounds, to, ENTER_MS, Finish::Nothing))
    }

    /// Leaves compact mode: back to the normal size (at least the minimum
    /// size of `display`, the display of `bounds`), centred and fitted into
    /// the work area, the minimum size restored when that animation
    /// completes. Without a normal size, the minimum size of `display`, and
    /// the window grown to it only when it is smaller.
    pub fn leave(&mut self, port: &dyn WindowPort, bounds: Rect, display: Option<&Display>) -> Leave {
        self.aspect_held = true;
        let size = bounds.size();
        let min_size = min_size_for(display);
        let Some(normal) = self.normal_size else {
            self.apply_min_size(port, min_size);
            if size.width < min_size.width || size.height < min_size.height {
                let grown = Rect {
                    width: js_max(size.width, min_size.width),
                    height: js_max(size.height, min_size.height),
                    ..bounds
                };
                port.set_bounds(clamp_to(grown, display));
            }
            return Leave { size, animation: None };
        };
        let width = js_max(normal.width, min_size.width);
        let height = js_max(normal.height, min_size.height);
        let target = Rect {
            x: bounds.x - js_round((width - bounds.width) / 2.0),
            y: bounds.y - js_round((height - bounds.height) / 2.0),
            width,
            height,
        };
        let animation = self.animate(bounds, clamp_to(target, display), LEAVE_MS, Finish::Leave { min_size });
        Leave { size, animation: Some(animation) }
    }

    /// One step of `animation`.
    pub fn tick(&mut self, port: &dyn WindowPort, animation: &mut Animation) -> Tick {
        if animation.generation != self.generation || port.is_destroyed() {
            return Tick::Done { completed: false };
        }
        animation.step += 1;
        let progress = f64::from(animation.step.min(animation.steps)) / f64::from(animation.steps);
        let t = 1.0 - (1.0 - progress).powi(2);
        let lerp = |a: f64, b: f64| js_round(a + (b - a) * t);
        let (from, to) = (animation.from, animation.to);
        port.set_bounds(Rect {
            x: lerp(from.x, to.x),
            y: lerp(from.y, to.y),
            width: lerp(from.width, to.width),
            height: lerp(from.height, to.height),
        });
        if animation.step < animation.steps {
            return Tick::Continue;
        }
        // After the last bounds: a close in between saves the normal size.
        if let Finish::Leave { min_size } = animation.finish {
            self.apply_min_size(port, min_size);
            self.normal_size = None;
        }
        self.animating = false;
        Tick::Done { completed: true }
    }

    fn apply_min_size(&mut self, port: &dyn WindowPort, min_size: Size) {
        if let Err(err) = self.geometry.apply_min_size_if_changed(port, min_size) {
            log::error!("[window] failed to set the minimum size: {err}");
        }
    }

    /// The minimum size the WINDOW_SET_MIN_SIZE handler applies: each side
    /// at least 1 (`Math.max`), fractions kept.
    pub fn set_min_size(&mut self, port: &dyn WindowPort, width: f64, height: f64) {
        self.apply_min_size(port, Size { width: js_max(width, 1.0), height: js_max(height, 1.0) });
    }

    /// The `display-metrics-changed` listener: unless compact mode is on or
    /// the window is maximized or full screen, the minimum size of the
    /// work area of `display` (the display of `bounds`), then the bounds
    /// fitted into it when they are not.
    pub fn work_area_changed(
        &mut self,
        port: &dyn WindowPort,
        bounds: Rect,
        display: Option<&Display>,
        maximized_or_full_screen: bool,
    ) {
        if self.in_compact_mode() || maximized_or_full_screen {
            return;
        }
        self.apply_min_size(port, min_size_for(display));
        let clamped = clamp_to(bounds, display);
        if clamped != bounds {
            port.set_bounds(clamped);
        }
    }
}

#[cfg(test)]
#[path = "window_geometry_tests.rs"]
mod tests;
