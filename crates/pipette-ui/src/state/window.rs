// SPDX-License-Identifier: GPL-2.0-or-later
//! The app's one window: opened at the saved size and position, hidden rather
//! than closed while the tray can bring it back, and saved as `windowState`
//! when it goes and when the app quits.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Decorations, Entity, Global, Task, TaskExt as _,
    WeakEntity, Window, WindowBounds, point, px, size,
};

use super::app_state;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use super::frame::Frames;
use super::window_state::{
    self, Display, NormalWindow, Rect, Size, WindowReadout, display_matching, load_window_state, place,
    place_by_system,
};
use crate::app;
use crate::components::modal_count;
use crate::screens::RootView;

/// The window's bounds as last seen, for a window that is closed already.
#[derive(Default)]
struct LastBounds(Option<NormalWindow>);

impl Global for LastBounds {}

struct MainWindow {
    handle: AnyWindowHandle,
    root: WeakEntity<RootView>,
}

impl Global for MainWindow {}

/// How often, and how long, a window is waited for to leave full screen, and
/// what its animation gets after that.
const FULL_SCREEN_POLL: Duration = Duration::from_millis(100);
const FULL_SCREEN_POLLS: u32 = 50;
const FULL_SCREEN_SETTLE: Duration = Duration::from_secs(1);

/// The window while it is hidden, or about to be.
#[derive(Clone)]
struct Away {
    /// Shows it (`true`) or hides it.
    visibility: Rc<dyn Fn(bool) -> bool>,
    /// It was taken out of full screen, to go back to it.
    full_screen: bool,
}

#[derive(Default)]
struct Hidden(Option<Away>);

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
pub(super) fn position_known(cx: &App) -> bool {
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
    let handle = cx.try_global::<MainWindow>()?.handle;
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

/// Whether closing `window` would lose work: an open dialog, which may hold
/// what is not saved yet, or a typing test that is not finished or saved.
pub(super) fn holds_work(window: &Window, cx: &App) -> bool {
    let testing = || {
        let root = cx.try_global::<MainWindow>()?.root.upgrade()?;
        let screen = root.read(cx).typing_screen(cx)?;
        Some(screen.read(cx).holds_run())
    };
    modal_count(window, cx) > 0 || testing().unwrap_or(false)
}

/// Hides `window` with all that is open in it; false where it cannot be.
pub(super) fn hide(window: &Window, cx: &mut App) -> bool {
    let Some(visibility) = (app_state(cx).visibility)(window) else { return false };
    remember(window, cx);
    save_window_state(cx);
    let full_screen = app_state(cx).leaves_full_screen_to_hide && window.is_fullscreen();
    if full_screen {
        window.toggle_fullscreen();
    }
    let away = Away { visibility: visibility.into(), full_screen };
    cx.set_global(Hidden(Some(away.clone())));
    tell_session(true, cx);
    let handle = window.window_handle();
    // After this update: the system tells the window at once.
    cx.spawn(async move |cx| {
        let left = !away.full_screen || left_full_screen(handle, cx).await;
        // The window may have been asked for again while it was waited for.
        let wanted = cx.update(|cx| {
            cx.try_global::<Hidden>().is_some_and(|hidden| {
                hidden.0.as_ref().is_some_and(|now| Rc::ptr_eq(&now.visibility, &away.visibility))
            })
        });
        if !wanted || (left && (away.visibility)(false)) {
            return;
        }
        // It stays on the screen; it may have gone half way.
        (away.visibility)(true);
        cx.update(|cx| {
            cx.set_global(Hidden::default());
            tell_session(false, cx);
        });
    })
    .detach();
    true
}

/// Whether `window` has left full screen, with its animation over.
async fn left_full_screen(window: AnyWindowHandle, cx: &mut AsyncApp) -> bool {
    for _ in 0..FULL_SCREEN_POLLS {
        let full_screen = cx.update(|cx| window.update(cx, |_, window, _| window.is_fullscreen()));
        if !matches!(full_screen, Ok(true)) {
            cx.background_executor().timer(FULL_SCREEN_SETTLE).await;
            return true;
        }
        cx.background_executor().timer(FULL_SCREEN_POLL).await;
    }
    false
}

/// Opens a new window in the place of one the system cannot show again: what
/// was open in it is lost, but the app can be used.
fn replace(old: AnyWindowHandle, away: Away, cx: &mut App) {
    log::error!("[app] the hidden window cannot be shown again; opening another");
    let opened = open_main_window(cx);
    cx.spawn(async move |cx| {
        let opened = opened.await;
        cx.update(|cx| match opened {
            Ok(_) => {
                if let Err(err) = old.update(cx, |_, window, _| window.remove_window()) {
                    log::warn!("The hidden window could not be closed: {err}");
                }
            }
            // The next request tries to show it again.
            Err(_) => cx.set_global(Hidden(Some(away))),
        });
    })
    .detach();
}

/// A window off the screen watches nothing of the keyboard.
fn tell_session(hidden: bool, cx: &App) {
    app_state(cx).session.read(cx).handle().set_window_hidden(hidden);
}

/// Ends what went on for a window that is closed and not replaced. The next one
/// starts on other tabs, so what was picked in this one would be pasted unseen.
pub(super) fn forget_closed(cx: &mut App) {
    tell_session(true, cx);
    app_state(cx).session.read(cx).handle().set_device_list_active(false);
    let editor = app_state(cx).editor.clone();
    editor.update(cx, |editor, cx| editor.clear_picked(cx));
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
            Some(away) => cx
                .spawn(async move |cx| {
                    let shown = (away.visibility)(true);
                    cx.update(|cx| {
                        if !shown {
                            return replace(window, away, cx);
                        }
                        activate(window, true, cx);
                        if away.full_screen {
                            let _ = window.update(cx, |_, window, _| {
                                if !window.is_fullscreen() {
                                    window.toggle_fullscreen();
                                }
                            });
                        }
                    });
                })
                .detach(),
        }
        return;
    }
    if !super::lifecycle::is_quitting(cx) && !cx.default_global::<Opening>().0 {
        open_main_window(cx).detach_and_log_err(cx);
    }
}

/// Whether a window is on its way.
pub(super) fn is_opening(cx: &App) -> bool {
    cx.try_global::<Opening>().is_some_and(|opening| opening.0)
}

/// Opens the window of a launch, or none yet with `startInTray` and
/// `trayResident` on: it opens only if the tray icon is not shown.
pub fn open_first_window(cx: &mut App) {
    if main_window(cx).is_some() || cx.default_global::<Opening>().0 {
        return;
    }
    follow_displays(cx);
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
    let placement = if position_known(cx) {
        let areas: Vec<_> = displays.iter().map(|display| display.bounds).collect();
        place(load_window_state(stored.as_ref(), &areas), &displays, primary)
    } else {
        place_by_system(stored.as_ref(), &displays)
    };
    let Size { width, height } = placement.bounds.size();
    let window_size = size(px(width as f32), px(height as f32));
    let bounds = if placement.positioned {
        let origin = point(px(placement.bounds.x as f32), px(placement.bounds.y as f32));
        Bounds::new(origin, window_size)
    } else {
        Bounds::centered(None, window_size, cx)
    };
    // What it is without what the system makes of it, which may be to open it
    // maximized.
    let asked = WindowReadout {
        bounds: placement.bounds,
        visible: true,
        minimized: false,
        position_known: position_known(cx),
    };
    let mut options = app::window_options(cx);
    options.window_bounds = Some(WindowBounds::Windowed(bounds));
    options.window_min_size =
        Some(size(px(placement.min_size.width as f32), px(placement.min_size.height as f32)));
    cx.default_global::<Opening>().0 = true;
    // Before its view is built, which may make it compact at once.
    super::window_controls::reset(cx);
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
            cx.set_global(MainWindow { handle: window, root: view.downgrade() });
            cx.set_global(LastBounds(Some(NormalWindow::new(asked, Instant::now()))));
            cx.set_global(Hidden::default());
            tell_session(false, cx);
        });
        window.update(cx, |_, window, cx| {
            // On Wayland it has its size only once the system has answered.
            if asked.position_known {
                remember(window, cx);
            }
            window.on_window_should_close(cx, super::lifecycle::close_requested);
        })?;
        Ok((window, view))
    })
}

/// How long a change of the displays is left to the system, which moves the
/// windows of a display that went.
const DISPLAYS_SETTLE: Duration = Duration::from_millis(500);

/// Fits the window to the displays whenever they change.
fn follow_displays(cx: &mut App) {
    cx.observe_displays(|_, cx| {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(DISPLAYS_SETTLE).await;
            cx.update(fit_to_displays);
        })
        .detach();
    })
    .detach();
}

fn fit_to_displays(cx: &mut App) {
    if cx.try_global::<Hidden>().is_some_and(|hidden| hidden.0.is_some()) {
        return;
    }
    let Some(window) = cx.try_global::<MainWindow>().map(|window| window.handle) else { return };
    // Fails only for a window that is closed.
    window.update(cx, |_, window, cx| super::window_controls::displays_changed(window, cx)).ok();
}

/// For each change of the window's bounds, which may take it to another
/// display.
pub(crate) fn bounds_changed(window: &mut Window, cx: &mut App) {
    remember(window, cx);
    if cx.try_global::<Hidden>().is_none_or(|hidden| hidden.0.is_none()) {
        super::window_controls::follow_display(window, cx);
    }
}

/// The shadow drawn around `window`, as the width and height it adds to the
/// window's. A window on Wayland opens at a size without it. An edge the window
/// is tiled to has none.
pub(super) fn shadow(window: &Window) -> Size {
    let (Decorations::Client { tiling }, Some(inset)) = (window.window_decorations(), window.client_inset())
    else {
        return Size { width: 0., height: 0. };
    };
    let edges = |tiled: [bool; 2]| tiled.into_iter().filter(|tiled| !tiled).count() as f64;
    let inset = f64::from(inset.as_f32());
    Size {
        width: inset * edges([tiling.left, tiling.right]),
        height: inset * edges([tiling.top, tiling.bottom]),
    }
}

/// Keeps the window's bounds, to be saved when it is gone: the position of
/// its frame, and the size of its content.
fn remember(window: &Window, cx: &mut App) {
    // A hidden window does not say what it is like on the screen: the system may
    // have dropped its state.
    if cx.try_global::<Hidden>().is_some_and(|hidden| hidden.0.is_some()) {
        return;
    }
    let mut bounds = rect(window.bounds());
    // Windows moves a minimized window off all displays, and does not call it
    // maximized.
    if cfg!(windows) && display_matching(&bounds, &displays(cx).0).is_none() {
        return;
    }
    let position_known = position_known(cx);
    if !position_known {
        let shadow = shadow(window);
        bounds.width -= shadow.width;
        bounds.height -= shadow.height;
    }
    // Compact mode's size is not the one to open with.
    if let Some(size) = super::window_controls::normal_size(cx) {
        let last = cx.try_global::<LastBounds>().and_then(|last| last.0);
        let size = last.map_or(size, |normal| normal.readout().bounds.size());
        bounds.width = size.width;
        bounds.height = size.height;
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    if position_known && let Some((left, top)) = cx.default_global::<Frames>().offset(window) {
        bounds.x -= left;
        bounds.y -= top;
    }
    let readout = WindowReadout { bounds, visible: true, minimized: false, position_known };
    let (filling, now) = (window.is_maximized() || window.is_fullscreen(), Instant::now());
    match &mut cx.default_global::<LastBounds>().0 {
        Some(normal) => normal.see(readout, filling, now),
        none => *none = Some(NormalWindow::new(readout, now)),
    }
}

/// Saves the window's bounds as `windowState`. A window that was not seen
/// keeps the state saved before.
pub fn save_window_state(cx: &mut App) {
    let Some(normal) = cx.try_global::<LastBounds>().and_then(|last| last.0) else { return };
    let config = app_state(cx).config.clone();
    let previous = config.read(cx).value("windowState").cloned();
    let Some(state) = window_state::state_to_save(normal.readout(), previous.as_ref()) else { return };
    config.update(cx, |config, cx| config.set("windowState", window_state::to_value(state), cx));
}
