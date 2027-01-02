// SPDX-License-Identifier: GPL-2.0-or-later
//! Taking the window off the screen without closing it, so that what is open
//! in it stays, which GPUI has no call for.

use std::rc::Rc;

use gpui_kit::Window;

/// Shows the window again (`true`) or hides it, and says whether that worked.
/// The system tells the window about it at once, so it is called outside of
/// any update of the app.
pub type Visibility = Box<dyn Fn(bool) -> bool>;

/// How the app hides its window: [`of`], or what a test gives instead.
pub type Hider = Rc<dyn Fn(&Window) -> Option<Visibility>>;

/// The [`Visibility`] of `window`; `None` where it cannot be hidden.
#[cfg(target_os = "linux")]
pub(super) fn of(window: &Window) -> Option<Visibility> {
    use std::cell::RefCell;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::window_x11::X11Window;

    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Xcb(handle) => {
            let id = handle.window.get();
            // Hidden only where it can be reached to be shown again.
            X11Window::open(None, id)
                .inspect_err(|err| log::warn!("The X11 window is not reached: {err}"))
                .ok()?;
            let withdrawn = RefCell::new(None);
            Some(Box::new(move |visible| {
                let done = if visible {
                    // Kept until it is shown, for another try.
                    let shown = X11Window::show_again(None, id, withdrawn.borrow().as_ref());
                    shown.map(|()| drop(withdrawn.borrow_mut().take()))
                } else {
                    X11Window::open(None, id).and_then(|x11| x11.withdraw()).map(|found| {
                        *withdrawn.borrow_mut() = Some(found);
                        gpui_platform_linux::release_x11_renderer(id);
                    })
                };
                done.inspect_err(|err| log::warn!("The window could not be shown or hidden: {err}")).is_ok()
            }))
        }
        RawWindowHandle::Wayland(handle) => {
            let surface = handle.surface.as_ptr();
            // Fails only for a window that is gone: the compositor answers
            // every commit of one that is there.
            Some(Box::new(move |visible| gpui_platform_linux::set_wayland_window_hidden(surface, !visible)))
        }
        _ => None,
    }
}

/// The [`Visibility`] of `window`; `None` where it cannot be hidden.
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(super) fn of(window: &Window) -> Option<Visibility> {
    pipette_native::window_visibility(window)
        .inspect_err(|err| log::warn!("The window cannot be hidden: {err}"))
        .ok()
}

/// The [`Visibility`] of `window`; `None` where it cannot be hidden.
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub(super) fn of(_: &Window) -> Option<Visibility> {
    None
}
