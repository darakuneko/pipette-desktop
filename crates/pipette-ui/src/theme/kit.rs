// SPDX-License-Identifier: GPL-2.0-or-later
//! Writes the palette and the UI zoom into GPUI Kit's theme, which draws its
//! inputs, menus and scrollbars.

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{App, Hsla, px};

use super::color::{hex, mix_srgb, with_alpha};
use super::{ActivePalette as _, ColorScheme};
use crate::metrics::{RADIUS_LG_PX, RADIUS_PX, REM_PX};

/// Call after the palette or the zoom factor changes.
pub(crate) fn sync(cx: &mut App) {
    let palette = cx.palette();
    let mode = match cx.color_scheme() {
        ColorScheme::Light => ThemeMode::Light,
        ColorScheme::Dark => ThemeMode::Dark,
    };
    let zoom = crate::zoom::zoom_factor(cx) as f32 / 100.;
    // Loading a mode replaces the colours, so it comes first.
    Theme::update(cx, |theme| theme.mode = mode);
    Theme::update(cx, |theme| {
        let color = |value| Hsla::from(value);
        // Root takes the rem size of every window from the font size.
        theme.font_size = px(REM_PX * zoom);
        theme.mono_font_size = px(12. * zoom);
        theme.radius = px(RADIUS_PX * zoom);
        theme.radius_lg = px(RADIUS_LG_PX * zoom);
        // Focus shows as an accent border, with no ring around the control.
        theme.focus_ring = false;

        theme.background = color(palette.surface);
        theme.foreground = color(palette.content);
        theme.border = color(palette.edge);
        theme.input = color(palette.edge);
        theme.ring = color(palette.accent);
        theme.caret = color(palette.content);
        theme.selection = color(with_alpha(palette.accent, 0.3));
        theme.primary = color(palette.accent);
        theme.primary_hover = color(with_alpha(palette.accent, 0.9));
        theme.primary_active = color(palette.accent);
        theme.primary_foreground = color(palette.content_inverse);
        theme.secondary = color(palette.surface_dim);
        theme.secondary_hover = color(palette.surface_dim);
        theme.secondary_active = color(palette.surface_dim);
        theme.secondary_foreground = color(palette.content_secondary);
        theme.muted = color(palette.surface_dim);
        theme.muted_foreground = color(palette.content_muted);
        theme.accent = color(palette.surface_dim);
        theme.accent_foreground = color(palette.content);
        theme.popover = color(palette.surface_raised);
        theme.popover_foreground = color(palette.content);
        theme.colors.list = color(palette.surface_raised);
        theme.list_hover = color(palette.surface_dim);
        theme.list_active = color(with_alpha(palette.accent, 0.1));
        theme.list_active_border = color(palette.accent);
        theme.link = color(palette.accent);
        theme.link_hover = color(palette.accent_hover);
        theme.link_active = color(palette.accent);
        theme.danger = color(palette.danger);
        theme.danger_foreground = color(palette.content_inverse);
        theme.success = color(palette.success);
        theme.success_foreground = color(palette.content_inverse);
        theme.warning = color(palette.warning);
        theme.warning_foreground = color(palette.content_inverse);
        theme.scrollbar = color(with_alpha(palette.surface, 0.));
        theme.scrollbar_thumb = color(palette.edge_strong);
        theme.scrollbar_thumb_hover = color(mix_srgb(palette.edge_strong, 0.5, palette.content_muted, 0.5));
        theme.window_border = color(palette.edge);
        theme.slider_bar = color(palette.accent);
        // The thumb is white in both schemes, as the toggle's knob is.
        theme.slider_thumb = color(hex(0xffffff));
        theme.title_bar = color(palette.surface_alt);
        theme.title_bar_border = color(palette.edge);
        theme.overlay = color(crate::metrics::backdrop());
    });
}
