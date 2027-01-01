// SPDX-License-Identifier: GPL-2.0-or-later
//! The window as the typing test's view-only mode changes it: compact mode and
//! its animation, the aspect ratio and minimum size, keeping the window on top
//! and its opacity. What is decided is in `window_geometry.rs`; this puts it
//! on the window.
//!
//! On X11 all of it works but the opacity, which is not set on Linux. On
//! Wayland the window has a size and a minimum size: a client cannot place
//! itself, keep an aspect ratio or stay on top there. On Windows and macOS see `window_native.rs`.

use std::cell::RefCell;
use std::time::Duration;

use gpui_kit::{App, DisplayId, Global, Task, Window};

use super::window::{position_known, shadow};
use super::window_geometry::{
    Animation, ApplyHints, Change, Controller, Hints, STEP_MS, Tick, WindowPort, clamp_view_only_opacity,
    min_size_for,
};
use super::window_state::{Display, Rect, Size, display_matching};

/// Whether a window can be kept on top: not in a Wayland session, decided
/// from the environment, so an X11 window under XWayland counts as unable too.
pub fn always_on_top_supported() -> bool {
    cfg!(any(windows, target_os = "macos")) || on_top_in(|name| std::env::var(name).ok())
}

fn on_top_in(var: impl Fn(&str) -> Option<String>) -> bool {
    let display = var("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty());
    let session = var("XDG_SESSION_TYPE").is_some_and(|value| value.contains("wayland"));
    !display && !session
}

/// Whether the opacity changes anything: on Windows and macOS only.
pub fn opacity_supported() -> bool {
    cfg!(any(windows, target_os = "macos"))
}

#[derive(Default)]
struct Controls {
    controller: Controller,
    /// The hints the window has.
    applied: Option<Hints>,
    on_top: bool,
    /// The display the minimum size was last taken from.
    display: Option<DisplayId>,
}

impl Global for Controls {}

/// Records what the controller asks of the window, to be done after it has
/// decided.
#[derive(Default)]
struct Asked {
    bounds: RefCell<Option<Rect>>,
}

impl ApplyHints for Asked {
    fn apply_hints(&self, _: Hints, _: Change) -> Result<(), String> {
        // The whole set of hints is applied after the call.
        Ok(())
    }
}

impl WindowPort for Asked {
    fn set_bounds(&self, bounds: Rect) {
        *self.bounds.borrow_mut() = Some(bounds);
    }

    fn is_destroyed(&self) -> bool {
        false
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod platform {
    use gpui_kit::{Window, px, size};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use crate::state::window_geometry::{Hints, js_round};
    use crate::state::window_state::{Rect, Size};
    use crate::state::window_x11::{Place, X11Window};

    /// The X11 window behind `window`; `None` on Wayland.
    fn x11(window: &Window) -> Option<X11Window> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let id = match handle.as_raw() {
            RawWindowHandle::Xcb(handle) => handle.window.get(),
            _ => return None,
        };
        X11Window::open(None, id).inspect_err(|err| log::warn!("The X11 window is not reached: {err}")).ok()
    }

    /// The frame's place and the content's size, in logical pixels.
    pub(super) fn bounds(window: &Window) -> Rect {
        let scale = f64::from(window.scale_factor());
        let place = x11(window).and_then(|x11| x11.place().ok());
        place.map_or_else(
            || super::content(window),
            |p| Rect {
                x: f64::from(p.x) / scale,
                y: f64::from(p.y) / scale,
                width: f64::from(p.width) / scale,
                height: f64::from(p.height) / scale,
            },
        )
    }

    pub(super) fn frame(_: &Window) -> Size {
        Size { width: 0.0, height: 0.0 }
    }

    pub(super) fn set_bounds(window: &mut Window, bounds: Rect) {
        let scale = f64::from(window.scale_factor());
        let Some(x11) = x11(window) else {
            window.resize(size(px(bounds.width as f32), px(bounds.height as f32)));
            return;
        };
        let pixels = |value: f64| js_round(value * scale);
        let place = Place {
            x: pixels(bounds.x) as i32,
            y: pixels(bounds.y) as i32,
            width: pixels(bounds.width).max(1.0) as u32,
            height: pixels(bounds.height).max(1.0) as u32,
        };
        if let Err(err) = x11.set_place(place) {
            log::warn!("The window could not be resized: {err}");
        }
    }

    /// Whether the hints were taken; Wayland takes the minimum size only.
    pub(super) fn set_hints(window: &Window, hints: Hints) -> bool {
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Wayland(handle) = handle.as_raw()
        {
            return hints.min_size.is_some_and(|(width, height)| {
                let min_size = size(px(width as f32), px(height as f32));
                gpui_platform_linux::set_wayland_window_min_size(handle.surface.as_ptr(), min_size)
            });
        }
        let scale = f64::from(window.scale_factor());
        x11(window).is_some_and(|x11| {
            x11.set_hints(hints, scale)
                .inspect_err(|err| log::warn!("The size hints could not be set: {err}"))
                .is_ok()
        })
    }

    pub(super) fn set_on_top(window: &Window, on: bool) -> bool {
        x11(window).is_some_and(|x11| {
            x11.set_above(on)
                .inspect_err(|err| log::warn!("The window could not be kept on top: {err}"))
                .is_ok()
        })
    }

    pub(super) fn set_opacity(_: &Window, _: f64) {}
}

#[cfg(any(windows, target_os = "macos"))]
#[path = "window_native.rs"]
mod platform;

/// The content's place and size as GPUI knows them.
fn content(window: &Window) -> Rect {
    let bounds = window.bounds();
    Rect {
        x: bounds.origin.x.as_f32().into(),
        y: bounds.origin.y.as_f32().into(),
        width: bounds.size.width.as_f32().into(),
        height: bounds.size.height.as_f32().into(),
    }
}

/// The size of the window's content.
pub fn content_size(window: &Window) -> (f64, f64) {
    let size = window.viewport_size();
    (size.width.as_f32().into(), size.height.as_f32().into())
}

/// The display `window` is on, for its `bounds`.
fn display(window: &Window, bounds: Rect, cx: &App) -> Option<Display> {
    let rect = |b: gpui_kit::Bounds<gpui_kit::Pixels>| Rect {
        x: b.origin.x.as_f32().into(),
        y: b.origin.y.as_f32().into(),
        width: b.size.width.as_f32().into(),
        height: b.size.height.as_f32().into(),
    };
    if !position_known(cx) {
        // The bounds do not say where the window is, and they hold its shadow,
        // which needs no room.
        let shadow = shadow(window);
        return window.display(cx).map(|on| {
            let area = rect(on.visible_bounds());
            let (width, height) = (area.width + shadow.width, area.height + shadow.height);
            Display { bounds: rect(on.bounds()), work_area: Rect { width, height, ..area } }
        });
    }
    let displays: Vec<Display> = cx
        .displays()
        .iter()
        .map(|d| Display { bounds: rect(d.bounds()), work_area: rect(d.visible_bounds()) })
        .collect();
    display_matching(&bounds, &displays).or(displays.first()).copied()
}

/// The controls of the window, made with the minimum size it opened with.
fn controls(window: &Window, cx: &mut App) -> Controls {
    if cx.has_global::<Controls>() {
        return cx.remove_global::<Controls>();
    }
    let min_size = min_size_for(display(window, content(window), cx).as_ref());
    Controls { controller: Controller::new(Some(min_size)), ..Controls::default() }
}

/// Runs `decide` on the controller, then does what it asked and gives the
/// window the hints it now wants.
fn act<R>(
    window: &mut Window,
    cx: &mut App,
    decide: impl FnOnce(&mut Controller, &dyn WindowPort) -> R,
) -> R {
    let mut controls = controls(window, cx);
    let asked = Asked::default();
    let result = decide(&mut controls.controller, &asked);
    let mut hints = controls.controller.window_hints();
    if !position_known(cx)
        && let (Some((width, height)), Some(on)) = (&mut hints.min_size, window.display(cx))
    {
        // A minimum size is one without the shadow, which `display` gives room.
        let room = on.visible_bounds().size;
        *width = (*width).min(room.width.as_f32() as i32);
        *height = (*height).min(room.height.as_f32() as i32);
    }
    if controls.applied != Some(hints) && platform::set_hints(window, hints) {
        controls.applied = Some(hints);
    }
    cx.set_global(controls);
    if let Some(bounds) = asked.bounds.into_inner() {
        platform::set_bounds(window, bounds);
    }
    result
}

/// Runs the steps of `animation` after its first, one every [`STEP_MS`].
fn animate(window: &mut Window, cx: &mut App, mut animation: Animation) -> Task<()> {
    let first = act(window, cx, |controller, port| controller.tick(port, &mut animation));
    if first != Tick::Continue {
        return Task::ready(());
    }
    window.spawn(cx, async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_millis(STEP_MS)).await;
            let step = cx.update(|window, cx| {
                act(window, cx, |controller, port| controller.tick(port, &mut animation))
            });
            if !matches!(step, Ok(Tick::Continue)) {
                return;
            }
        }
    })
}

/// Enters compact mode, or resizes it when it is on already, at the content
/// size `size` when given.
pub fn enter_compact_mode(window: &mut Window, cx: &mut App, size: Option<(f64, f64)>) {
    let bounds = platform::bounds(window);
    let frame = platform::frame(window);
    let size = size.map(|(width, height)| Size { width, height });
    let animation = act(window, cx, |controller, port| controller.enter(port, bounds, frame, size));
    if let Some(animation) = animation {
        animate(window, cx, animation).detach();
    }
}

/// Leaves compact mode. The task gives the size the window had, once it has
/// its size from before again.
pub fn leave_compact_mode(window: &mut Window, cx: &mut App) -> Task<(f64, f64)> {
    let bounds = platform::bounds(window);
    let display = display(window, bounds, cx);
    let leave = act(window, cx, |controller, port| controller.leave(port, bounds, display.as_ref()));
    let size = (leave.size.width, leave.size.height);
    let Some(animation) = leave.animation else { return Task::ready(size) };
    let done = animate(window, cx, animation);
    cx.spawn(async move |_| {
        done.await;
        size
    })
}

/// The size the default compact size `default` takes at the window's width.
pub fn fitted_size(window: &Window, default: (f64, f64)) -> (f64, f64) {
    let (width, _) = content_size(window);
    let (default_width, default_height) = default;
    if default_width <= 0.0 {
        return default;
    }
    (width, super::window_geometry::js_round(width * (default_height / default_width)))
}

/// Keeps the user's resizes to `ratio` (width to height); 0 releases it.
pub fn set_aspect_ratio(window: &mut Window, cx: &mut App, ratio: f64) {
    let frame = platform::frame(window);
    act(window, cx, |controller, port| controller.set_aspect_ratio(port, ratio, frame));
}

/// Sets the minimum size.
pub fn set_min_size(window: &mut Window, cx: &mut App, width: f64, height: f64) {
    act(window, cx, |controller, port| controller.set_min_size(port, width, height));
}

/// After a change of the displays: the minimum size and the window itself
/// fitted into the work area it is on now.
pub(crate) fn displays_changed(window: &mut Window, cx: &mut App) {
    let bounds = platform::bounds(window);
    let display = display(window, bounds, cx);
    let filling = window.is_maximized() || window.is_fullscreen();
    act(window, cx, |controller, port| controller.work_area_changed(port, bounds, display.as_ref(), filling));
}

/// The minimum size of the display the window was moved to.
pub(crate) fn follow_display(window: &mut Window, cx: &mut App) {
    let Some(on) = window.display(cx).map(|display| display.id()) else { return };
    let mut controls = controls(window, cx);
    let before = controls.display.replace(on);
    let compact = controls.controller.in_compact_mode();
    if compact {
        // Leaving it takes the minimum size of the display it is on then.
        controls.display = before;
    }
    cx.set_global(controls);
    if compact || before.is_none_or(|before| before == on) {
        return;
    }
    let min_size = min_size_for(display(window, content(window), cx).as_ref());
    set_min_size(window, cx, min_size.width, min_size.height);
}

/// Keeps the window above the others, or not.
pub fn set_always_on_top(window: &mut Window, cx: &mut App, on: bool) {
    let mut controls = controls(window, cx);
    if platform::set_on_top(window, on) {
        controls.on_top = on;
    }
    cx.set_global(controls);
}

/// Asks again for what the system forgets of a window that was off the screen.
pub(crate) fn shown_again(window: &mut Window, cx: &mut App) {
    if cx.try_global::<Controls>().is_some_and(|controls| controls.on_top) {
        platform::set_on_top(window, true);
    }
}

/// Sets the opacity, kept within 0.5 to 1; nothing where it is not supported.
pub fn set_opacity(window: &Window, opacity: f64) {
    if opacity_supported() {
        platform::set_opacity(window, clamp_view_only_opacity(opacity));
    }
}

/// The size to save for the window while compact mode is on.
pub(crate) fn normal_size(cx: &App) -> Option<Size> {
    cx.try_global::<Controls>().and_then(|controls| controls.controller.normal_size())
}

/// A window opened anew has none of the controls of the one before.
pub(crate) fn reset(cx: &mut App) {
    if cx.has_global::<Controls>() {
        cx.remove_global::<Controls>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wayland_session_cannot_keep_a_window_on_top() {
        let env = |pairs: &'static [(&str, &str)]| {
            move |name: &str| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| (*v).to_owned())
        };
        assert!(on_top_in(env(&[])));
        assert!(on_top_in(env(&[("WAYLAND_DISPLAY", ""), ("XDG_SESSION_TYPE", "x11")])));
        assert!(!on_top_in(env(&[("WAYLAND_DISPLAY", "wayland-0")])));
        assert!(!on_top_in(env(&[("XDG_SESSION_TYPE", "wayland")])));
    }
}
