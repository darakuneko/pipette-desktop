// SPDX-License-Identifier: GPL-2.0-or-later
//! The window calls of Windows and macOS for `window_controls.rs`, through
//! pipette-native, the crate the Tauri app makes them with.
//!
//! Never compiled: this port is built and tested on Linux only. Keeping the
//! window on top has no call in pipette-native or GPUI, so it is reported as
//! not supported, and the minimum size is left as the window opened with.

use gpui_kit::{Window, px, size};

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
    if cfg!(target_os = "macos") {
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
    pipette_native::set_content_aspect_ratio(window, hints.aspect)
        .inspect_err(|err| log::warn!("The aspect ratio could not be set: {err}"))
        .is_ok()
}

pub(super) fn set_on_top(_: &Window, _: bool) -> bool {
    false
}

pub(super) fn set_opacity(window: &Window, opacity: f64) {
    if let Err(err) = pipette_native::set_opacity(window, opacity) {
        log::warn!("The window's opacity could not be set: {err}");
    }
}
