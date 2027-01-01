// SPDX-License-Identifier: GPL-2.0-or-later
//! Setting up the application and opening its windows.
//!
//! App state (the theme choice, the language, the zoom) is held in globals of
//! the application, so it stays while no window is open, and a window opened
//! again shows it as it was.

use gpui_kit::{
    AnyWindowHandle, App, Bounds, Entity, Render, Task, TextRenderingMode, TitlebarOptions, Window,
    WindowBounds, WindowDecorations, WindowOptions, px, size,
};

use crate::theme::{self, ColorScheme};

/// The window's title and the application id the system groups it by: the
/// Tauri app's identifier, which the Windows shortcuts carry, and the
/// `StartupWMClass` of the desktop entry (packaging/linux).
pub const APP_TITLE: &str = "Pipette";
pub const APP_ID: &str = "app.pipette.desktop";

/// The smallest window of the app, in pixels; smaller displays limit it.
pub const MIN_WINDOW_SIZE: (f32, f32) = (1280., 1024.);
/// The size of a first window.
pub const DEFAULT_WINDOW_SIZE: (f32, f32) = (1440., 1024.);

/// Call once before any window opens.
pub fn init(cx: &mut App) {
    // The Windows AppUserModelID, and the name notifications show.
    cx.set_app_identity(APP_ID, APP_TITLE);
    gpui_kit::init(cx);
    // Text is smoothed in grey levels, not in subpixel colours.
    cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
    crate::zoom::init(cx);
    crate::i18n::init(cx);
    theme::init(cx);
    crate::keyboard::prime_turned_legends(cx);
}

/// The options of the main window: server-side decorations where the
/// compositor has them, else the app draws its own title bar.
pub fn window_options(cx: &App) -> WindowOptions {
    let display = cx.primary_display().map(|display| display.bounds().size);
    let fit = |(width, height): (f32, f32)| match display {
        Some(display) => size(px(width).min(display.width), px(height).min(display.height)),
        None => size(px(width), px(height)),
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, fit(DEFAULT_WINDOW_SIZE), cx))),
        window_min_size: Some(fit(MIN_WINDOW_SIZE)),
        titlebar: Some(TitlebarOptions { title: Some(APP_TITLE.into()), ..Default::default() }),
        window_decorations: Some(WindowDecorations::Server),
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    }
}

/// Makes `window` follow the system's colour scheme.
pub fn follow_system_appearance(window: &mut Window, cx: &mut App) {
    window
        .observe_window_appearance(|window, cx| {
            theme::set_system_scheme(ColorScheme::from(window.appearance()), cx);
        })
        .detach();
    theme::set_system_scheme(ColorScheme::from(window.appearance()), cx);
}

/// Opens a window showing the view `build` returns, on GPUI Kit's root, which
/// keeps focus inside modals and applies the zoom.
pub fn open_window<V: Render>(
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<V>)>> {
    gpui_kit::open_window(options, cx, move |window, cx| {
        follow_system_appearance(window, cx);
        build(window, cx)
    })
}
