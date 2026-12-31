// SPDX-License-Identifier: GPL-2.0-or-later
//! The app's one window: opened at the saved size and position, hidden rather
//! than closed while the tray can bring it back, and saved as `windowState`
//! when it goes and when the app quits.

use std::rc::Rc;

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Entity, Global, Task, TaskExt as _, Window, WindowBounds,
    point, px, size,
};

use super::app_state;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use super::frame::Frames;
use super::window_state::{self, Display, Rect, Size, WindowReadout, load_window_state, place};
use crate::app;
use crate::screens::RootView;

/// The window's bounds as last seen, for a window that is closed already.
#[derive(Default)]
struct LastBounds(Option<WindowReadout>);

impl Global for LastBounds {}

struct MainWindow(AnyWindowHandle);

impl Global for MainWindow {}

/// How to show the window again while it is hidden.
#[derive(Default)]
struct Hidden(Option<Rc<dyn Fn(bool)>>);

impl Global for Hidden {}

/// Set while the window is being opened, so that a second request does not
/// open a second one.
#[derive(Default)]
struct Opening(bool);

impl Global for Opening {}

fn rect(bounds: Bounds<gpui_kit::Pixels>) -> Rect {
    Rect {
        x: bounds.origin.x.as_f32().into(),
        y: bounds.origin.y.as_f32().into(),
        width: bounds.size.width.as_f32().into(),
        height: bounds.size.height.as_f32().into(),
    }
}

/// Whether windows can read and choose their own position: not on Wayland,
/// where the compositor places them.
fn position_known(cx: &App) -> bool {
    cx.compositor_name() != "Wayland"
}

fn displays(cx: &App) -> (Vec<Display>, Option<usize>) {
    let displays = cx.displays();
    let primary = cx
        .primary_display()
        .and_then(|primary| displays.iter().position(|display| display.id() == primary.id()));
    let displays = displays
        .iter()
        .map(|display| Display { bounds: rect(display.bounds()), work_area: rect(display.visible_bounds()) })
        .collect();
    (displays, primary)
}

/// The window that is open.
pub fn main_window(cx: &App) -> Option<AnyWindowHandle> {
    let handle = cx.try_global::<MainWindow>()?.0;
    cx.windows().contains(&handle).then_some(handle)
}

/// Whether the window is there but off the screen.
pub fn is_hidden(cx: &App) -> bool {
    main_window(cx).is_some() && cx.try_global::<Hidden>().is_some_and(|hidden| hidden.0.is_some())
}

/// Whether the window is there and on the screen.
pub(super) fn is_shown(cx: &App) -> bool {
    main_window(cx).is_some() && !is_hidden(cx)
}

/// Hides `window` with all that is open in it; false where it cannot be.
pub(super) fn hide(window: &Window, cx: &mut App) -> bool {
    let Some(visibility) = (app_state(cx).visibility)(window) else { return false };
    remember(window, cx);
    save_window_state(cx);
    let visibility: Rc<dyn Fn(bool)> = visibility.into();
    cx.set_global(Hidden(Some(Rc::clone(&visibility))));
    tell_session(true, cx);
    // After this update: the system tells the window at once.
    cx.spawn(async move |_| visibility(false)).detach();
    true
}

/// A window off the screen watches nothing of the keyboard.
fn tell_session(hidden: bool, cx: &App) {
    app_state(cx).session.read(cx).handle().set_window_hidden(hidden);
}

fn activate(window: AnyWindowHandle, shown_again: bool, cx: &mut App) {
    let done = window.update(cx, |_, window, cx| {
        window.activate_window();
        if shown_again {
            super::window_controls::shown_again(window, cx);
        }
    });
    if let Err(err) = done {
        log::warn!("The window could not be brought forward: {err}");
    }
}

/// Brings the window forward, shows it again, or opens it after it was closed.
pub fn reveal(cx: &mut App) {
    if let Some(window) = main_window(cx) {
        let hidden = cx.default_global::<Hidden>().0.take();
        if hidden.is_some() {
            tell_session(false, cx);
        }
        match hidden {
            None => activate(window, false, cx),
            Some(visibility) => cx
                .spawn(async move |cx| {
                    visibility(true);
                    cx.update(|cx| activate(window, true, cx));
                })
                .detach(),
        }
        return;
    }
    if !super::lifecycle::is_quitting(cx) && !cx.default_global::<Opening>().0 {
        open_main_window(cx).detach_and_log_err(cx);
    }
}

/// Opens the window of a launch, or none yet with `startInTray` and
/// `trayResident` on: it opens only if the tray icon is not shown.
pub fn open_first_window(cx: &mut App) {
    if main_window(cx).is_some() || cx.default_global::<Opening>().0 {
        return;
    }
    let config = app_state(cx).config.read(cx);
    if config.flag("startInTray") && config.flag("trayResident") {
        let tray = app_state(cx).tray.clone();
        tray.update(cx, |tray, cx| tray.hold_launch(cx));
    } else {
        open_main_window(cx).detach_and_log_err(cx);
    }
}

/// Opens the window at the saved size and position, fitted into a display.
pub fn open_main_window(cx: &mut App) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<RootView>)>> {
    let stored = app_state(cx).config.read(cx).value("windowState").cloned();
    let (displays, primary) = displays(cx);
    let areas: Vec<_> = displays.iter().map(|display| display.bounds).collect();
    let placement = place(load_window_state(stored.as_ref(), &areas), &displays, primary);
    let Size { width, height } = placement.bounds.size();
    let window_size = size(px(width as f32), px(height as f32));
    let bounds = if placement.positioned && position_known(cx) {
        let origin = point(px(placement.bounds.x as f32), px(placement.bounds.y as f32));
        Bounds::new(origin, window_size)
    } else {
        Bounds::centered(None, window_size, cx)
    };
    let mut options = app::window_options(cx);
    options.window_bounds = Some(WindowBounds::Windowed(bounds));
    options.window_min_size =
        Some(size(px(placement.min_size.width as f32), px(placement.min_size.height as f32)));
    cx.default_global::<Opening>().0 = true;
    let opened = app::open_window(options, cx, |window, cx| cx.new(|cx| RootView::new(window, cx)));
    cx.spawn(async move |cx| {
        let opened = opened.await;
        let (window, view) = match opened {
            Ok(opened) => opened,
            Err(err) => {
                cx.update(|cx| {
                    cx.default_global::<Opening>().0 = false;
                    // A window that never opened and no tray to try again
                    // from would leave the app running unseen.
                    if !cx.has_global::<MainWindow>() && !app_state(cx).tray.read(cx).is_shown() {
                        super::window_failed(&err.to_string(), cx);
                    } else if let Some(told) = super::lifecycle::tell_window_failed(&err.to_string(), cx) {
                        // The app goes on, so only the user has to know.
                        told.detach();
                    }
                });
                return Err(err);
            }
        };
        cx.update(|cx| {
            cx.default_global::<Opening>().0 = false;
            cx.set_global(MainWindow(window));
            cx.set_global(LastBounds::default());
            cx.set_global(Hidden::default());
            tell_session(false, cx);
            super::window_controls::reset(cx);
        });
        window.update(cx, |_, window, cx| {
            remember(window, cx);
            window.on_window_should_close(cx, super::lifecycle::close_requested);
        })?;
        Ok((window, view))
    })
}

/// Keeps the window's bounds, to be saved when it is gone: the position of
/// its frame, and the size of its content.
pub(crate) fn remember(window: &Window, cx: &mut App) {
    let mut bounds = rect(window.bounds());
    // Compact mode's size is not the one to open with.
    if let Some(size) = super::window_controls::normal_size(cx) {
        bounds.width = size.width;
        bounds.height = size.height;
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    if position_known(cx)
        && let Some((left, top)) = cx.default_global::<Frames>().offset(window)
    {
        bounds.x -= left;
        bounds.y -= top;
    }
    let readout =
        WindowReadout { bounds, visible: true, minimized: false, position_known: position_known(cx) };
    cx.set_global(LastBounds(Some(readout)));
}

/// Saves the window's bounds as `windowState`. A window that was not seen
/// keeps the state saved before.
pub fn save_window_state(cx: &mut App) {
    let Some(readout) = cx.try_global::<LastBounds>().and_then(|last| last.0) else { return };
    let config = app_state(cx).config.clone();
    let previous = config.read(cx).value("windowState").cloned();
    let Some(state) = window_state::state_to_save(readout, previous.as_ref()) else { return };
    config.update(cx, |config, cx| config.set("windowState", window_state::to_value(state), cx));
}
