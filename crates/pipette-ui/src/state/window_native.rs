// SPDX-License-Identifier: GPL-2.0-or-later
//! The window calls of Windows and macOS for `window_controls.rs`, through
//! pipette-native.

use gpui_kit::{Window, px, size};
use raw_window_handle::HasWindowHandle;

use crate::state::window_geometry::Hints;
use crate::state::window_state::{Rect, Size};

/// The frame's place and the content's size.
pub(super) fn bounds(window: &Window) -> Rect {
    super::content(window)
}

pub(super) fn frame(window: &Window) -> Size {
    if cfg!(target_os = "macos")
        && let Ok(frame) = pipette_native::frame_size(window)
    {
        return Size { width: frame.width, height: frame.height };
    }
    Size { width: 0.0, height: 0.0 }
}

pub(super) fn set_bounds(window: &mut Window, bounds: Rect) {
    // AppKit places and sizes at once; a window with none of its own behind it
    // (the test platform's) is sized by GPUI.
    if cfg!(target_os = "macos") && HasWindowHandle::window_handle(window).is_ok() {
        let frame = pipette_native::OuterFrame {
            x: bounds.x,
            y: bounds.y,
            width: bounds.width,
            height: bounds.height,
        };
        if let Err(err) = pipette_native::set_outer_frame(window, frame) {
            log::warn!("The window could not be resized: {err}");
        }
    } else {
        window.resize(size(px(bounds.width as f32), px(bounds.height as f32)));
    }
}

pub(super) fn set_hints(window: &Window, hints: Hints) -> bool {
    let ratio = pipette_native::set_content_aspect_ratio(window, hints.aspect)
        .inspect_err(|err| log::warn!("The aspect ratio could not be set: {err}"));
    let Some((width, height)) = hints.min_size else { return ratio.is_ok() };
    let side = |length: i32| u16::try_from(length.max(0)).unwrap_or(u16::MAX);
    let min_size = pipette_native::set_content_min_size(window, side(width), side(height))
        .inspect_err(|err| log::warn!("The minimum size could not be set: {err}"));
    ratio.is_ok() && min_size.is_ok()
}

pub(super) fn set_on_top(window: &Window, on: bool) -> bool {
    pipette_native::set_always_on_top(window, on)
        .inspect_err(|err| log::warn!("The window could not be kept on top: {err}"))
        .is_ok()
}

pub(super) fn set_opacity(window: &Window, opacity: f64) {
    if let Err(err) = pipette_native::set_opacity(window, opacity) {
        log::warn!("The window's opacity could not be set: {err}");
    }
}
