// SPDX-License-Identifier: GPL-2.0-or-later
//! The UI zoom: a percentage that scales the rem size of every window.

use gpui_kit::{App, Global};

pub const ZOOM_FACTOR_MIN: u32 = 50;
pub const ZOOM_FACTOR_MAX: u32 = 200;
pub const ZOOM_FACTOR_DEFAULT: u32 = 100;

struct Zoom(u32);

impl Global for Zoom {}

pub(crate) fn init(cx: &mut App) {
    cx.set_global(Zoom(ZOOM_FACTOR_DEFAULT));
}

/// Sets the zoom, in percent, within the allowed range. Windows built on GPUI
/// Kit's root follow at once.
pub fn set_zoom_factor(percent: u32, cx: &mut App) {
    cx.set_global(Zoom(percent.clamp(ZOOM_FACTOR_MIN, ZOOM_FACTOR_MAX)));
    crate::theme::sync_kit(cx);
    cx.refresh_windows();
}

/// The zoom in percent.
pub fn zoom_factor(cx: &App) -> u32 {
    cx.try_global::<Zoom>().map_or(ZOOM_FACTOR_DEFAULT, |zoom| zoom.0)
}
