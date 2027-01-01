// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved `windowState` of the main window and where the window opens:
//! the pure rules of the Tauri app (its window_state.rs and window_bounds.rs),
//! over device-independent pixels, which GPUI's pixels are.
//!
//! `windowState` is `{x, y, width, height}`. `x` and `y` both -1 is the
//! marker of a state with no position: the window then opens centered.

use std::time::{Duration, Instant};

use pipette_app_config::{Object, Value};

/// The minimum size of the window wherever the work area is large enough.
pub const MIN_SIZE: Size = Size { width: 1280.0, height: 1024.0 };

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn size(&self) -> Size {
        Size { width: self.width, height: self.height }
    }
}

/// `Math.min(a, b)`: NaN when either is, and -0 below +0. `f64::min`
/// returns the other operand for a NaN.
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `Math.max(a, b)`: NaN when either is, and +0 above -0.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

/// The minimum size actually enforceable on a work area of `work_area`: the
/// nominal minimum, shrunk to the work area where that is smaller.
pub fn effective_min_size(work_area: Size, min_width: f64, min_height: f64) -> Size {
    Size { width: js_min(min_width, work_area.width), height: js_min(min_height, work_area.height) }
}

/// `bounds` shrunk to fit inside `work_area` (never grown), then slid so the
/// whole rectangle lies within it. The size is settled first, so a rectangle
/// larger than the work area lands flush against its near edge.
pub fn clamp_bounds_to_work_area(bounds: Rect, work_area: Rect) -> Rect {
    let width = js_min(bounds.width, work_area.width);
    let height = js_min(bounds.height, work_area.height);
    let max_x = work_area.x + work_area.width - width;
    let max_y = work_area.y + work_area.height - height;
    Rect {
        x: js_min(js_max(bounds.x, work_area.x), max_x),
        y: js_min(js_max(bounds.y, work_area.y), max_y),
        width,
        height,
    }
}

/// The state of a window that never saved one: no position, and wider than the minimum, as the
/// keymap editor of a full-size keyboard needs.
pub const DEFAULT_STATE: Rect = Rect { x: -1.0, y: -1.0, width: 1440.0, height: MIN_SIZE.height };

/// A monitor in DIP.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub bounds: Rect,
    pub work_area: Rect,
}

/// The rectangle of `x, y, width, height` physical pixels at `scale`, in DIP.
pub fn to_dip(x: f64, y: f64, width: f64, height: f64, scale: f64) -> Rect {
    Rect { x: x / scale, y: y / scale, width: width / scale, height: height / scale }
}

pub fn has_saved_position(state: &Rect) -> bool {
    state.x != -1.0 || state.y != -1.0
}

/// The stored `windowState` when it is an object whose four fields are
/// numbers, whatever else it holds.
fn stored_rect(stored: Option<&Value>) -> Option<Rect> {
    let object = stored?.as_object()?;
    let number = |key: &str| match object.get(key) {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    };
    Some(Rect { x: number("x")?, y: number("y")?, width: number("width")?, height: number("height")? })
}

fn grown_to(min: Size, state: Rect) -> Rect {
    Rect { width: js_max(state.width, min.width), height: js_max(state.height, min.height), ..state }
}

/// The stored state grown to the minimum size, or
/// [`DEFAULT_STATE`] when there is none, it is malformed, or its center is on
/// none of `displays` (the displays' full bounds).
pub fn load_window_state(stored: Option<&Value>, displays: &[Rect]) -> Rect {
    let Some(state) = stored_rect(stored) else {
        return DEFAULT_STATE;
    };
    let state = grown_to(MIN_SIZE, state);
    let (center_x, center_y) = (state.x + state.width / 2.0, state.y + state.height / 2.0);
    let visible = displays.iter().any(|display| {
        center_x >= display.x
            && center_x < display.x + display.width
            && center_y >= display.y
            && center_y < display.y + display.height
    });
    if visible { state } else { DEFAULT_STATE }
}

/// How the window opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// The size, and the position when `positioned`.
    pub bounds: Rect,
    /// False: the window opens centered and `bounds.x` / `bounds.y` mean
    /// nothing.
    pub positioned: bool,
    pub min_size: Size,
}

/// The placement of `saved` (a [`load_window_state`] result):
/// a saved position picks the display it overlaps most, otherwise the
/// primary one (`primary`, an index into `displays`, or the first display);
/// the minimum size shrinks to that display's work area and the window is
/// fitted into it. With no display known, `saved` as it is.
pub fn place(saved: Rect, displays: &[Display], primary: Option<usize>) -> Placement {
    let positioned = has_saved_position(&saved);
    let display = if positioned {
        display_matching(&saved, displays).or_else(|| primary_display(displays, primary))
    } else {
        primary_display(displays, primary)
    };
    let Some(display) = display else {
        return Placement { bounds: saved, positioned, min_size: MIN_SIZE };
    };
    let work_area = display.work_area;
    let to_clamp = if positioned { saved } else { Rect { x: work_area.x, y: work_area.y, ..saved } };
    Placement {
        bounds: clamp_bounds_to_work_area(to_clamp, work_area),
        positioned,
        min_size: effective_min_size(work_area.size(), MIN_SIZE.width, MIN_SIZE.height),
    }
}

/// The placement where the window system places the windows (Wayland). The
/// stored position then says nothing: it is from another session, and may be
/// on a display that is gone. The window gets the stored size, or as much of it
/// as the display with the most room for it has, and a minimum size that fits
/// into all displays, as it may open on any.
pub fn place_by_system(stored: Option<&Value>, displays: &[Display]) -> Placement {
    let min_size = displays
        .iter()
        .fold(MIN_SIZE, |min, display| effective_min_size(display.work_area.size(), min.width, min.height));
    let saved = grown_to(min_size, stored_rect(stored).unwrap_or(DEFAULT_STATE));
    let area = |size: &Size| size.width * size.height;
    let size = displays
        .iter()
        .map(|display| effective_min_size(display.work_area.size(), saved.width, saved.height))
        .max_by(|a, b| area(a).total_cmp(&area(b)))
        .unwrap_or(saved.size());
    Placement {
        bounds: Rect { width: size.width, height: size.height, ..DEFAULT_STATE },
        positioned: false,
        min_size,
    }
}

fn primary_display(displays: &[Display], primary: Option<usize>) -> Option<&Display> {
    primary.and_then(|index| displays.get(index)).or_else(|| displays.first())
}

/// `screen.getDisplayMatching(rect)`: the first display with the largest
/// area in common with `rect`, if any has some.
pub fn display_matching<'a>(rect: &Rect, displays: &'a [Display]) -> Option<&'a Display> {
    let mut best: Option<(&Display, f64)> = None;
    for display in displays {
        let area = intersection_area(rect, &display.bounds);
        if area > 0.0 && best.is_none_or(|(_, best_area)| area > best_area) {
            best = Some((display, area));
        }
    }
    best.map(|(display, _)| display)
}

fn intersection_area(a: &Rect, b: &Rect) -> f64 {
    let width = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let height = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    if width > 0.0 && height > 0.0 { width * height } else { 0.0 }
}

/// What a window reports when its state is about to be saved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowReadout {
    /// In DIP.
    pub bounds: Rect,
    pub visible: bool,
    pub minimized: bool,
    /// False where the window system does not let a window read its own
    /// position (Wayland).
    pub position_known: bool,
}

/// How long a size has to last to be the window's own. Some systems give a
/// window the size of the screen, at once or in steps, before they say that it
/// is maximized.
const SETTLED: Duration = Duration::from_millis(200);

/// The window as it is when it does not fill the screen: what it opens with
/// again after it was closed maximized or full screen.
#[derive(Clone, Copy, Debug)]
pub struct NormalWindow {
    last: WindowReadout,
    since: Instant,
    settled: WindowReadout,
}

impl NormalWindow {
    pub fn new(readout: WindowReadout, now: Instant) -> Self {
        Self { last: readout, since: now, settled: readout }
    }

    /// The window is `readout` now; `filling` while it is maximized or full
    /// screen.
    pub fn see(&mut self, readout: WindowReadout, filling: bool, now: Instant) {
        if now.duration_since(self.since) >= SETTLED {
            self.settled = self.last;
        }
        if filling {
            self.last = self.settled;
        } else if readout != self.last {
            self.last = readout;
            self.since = now;
        }
    }

    pub fn readout(&self) -> WindowReadout {
        self.last
    }
}

/// The state to save for `window`, rounded to whole pixels, or none to keep the
/// stored one: for a hidden window (closed into the tray; an unmapped window
/// can report a stale position) and a minimized one (which reports an
/// off-screen position on Windows). Without a known position, the position of
/// `previous`, the stored state, is kept, or the no-position marker when there
/// is none.
pub fn state_to_save(window: WindowReadout, previous: Option<&Value>) -> Option<Rect> {
    if !window.visible || window.minimized {
        return None;
    }
    let current = window.bounds;
    let (x, y) = if window.position_known {
        (current.x.round(), current.y.round())
    } else {
        stored_rect(previous).map_or((DEFAULT_STATE.x, DEFAULT_STATE.y), |state| (state.x, state.y))
    };
    Some(Rect { x, y, width: current.width.round(), height: current.height.round() })
}

/// `{x, y, width, height}`, the stored form.
pub fn to_value(state: Rect) -> Value {
    let mut object = Object::new();
    object.insert("x", Value::Number(state.x));
    object.insert("y", Value::Number(state.y));
    object.insert("width", Value::Number(state.width));
    object.insert("height", Value::Number(state.height));
    Value::Object(object)
}
