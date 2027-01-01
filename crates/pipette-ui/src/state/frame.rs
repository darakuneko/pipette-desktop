// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the frame a window manager puts around the window begins, on X11.
//!
//! A window's bounds are those of its content, but a window manager puts the
//! frame at the position a new window asks for. Saving the content's position
//! would move the window down by its title bar at every start, so the frame's
//! is saved, which is also the position versions 0.5 and 0.6 saved.

use gpui_kit::{Global, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, Window as XWindow};
use x11rb::rust_connection::RustConnection;

/// GPUI's X11 platform creates a window this many of the screen's pixels
/// right of the position asked (vendor/gpui_platform_linux), so it is taken
/// off the saved position.
const CREATION_SHIFT: i32 = 2;

/// The connection the frame is asked over, opened at the first question.
#[derive(Default)]
pub(crate) struct Frames(Option<Option<X11>>);

impl Global for Frames {}

struct X11 {
    connection: RustConnection,
    root: XWindow,
    extents: Atom,
}

impl X11 {
    fn open() -> Option<Self> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        let extents = connection.intern_atom(false, b"_NET_FRAME_EXTENTS").ok()?.reply().ok()?.atom;
        Some(Self { connection, root, extents })
    }

    /// How far the content of `window` is from the top left of its frame, in
    /// the screen's pixels.
    fn offset(&self, window: XWindow) -> Option<(i32, i32)> {
        let connection = &self.connection;
        // What the window manager says of its frame, where it says it.
        let declared = connection
            .get_property(false, window, self.extents, AtomEnum::CARDINAL, 0, 4)
            .ok()?
            .reply()
            .ok()?;
        let declared: Vec<u32> = declared.value32().map(Iterator::collect).unwrap_or_default();
        if let [left, _, top, _] = declared[..] {
            return Some((i32::try_from(left).ok()?, i32::try_from(top).ok()?));
        }
        // Else the frame is the window's outermost parent below the root.
        let mut frame = window;
        loop {
            let parent = connection.query_tree(frame).ok()?.reply().ok()?.parent;
            if parent == self.root || parent == x11rb::NONE {
                break;
            }
            frame = parent;
        }
        let content = connection.translate_coordinates(window, self.root, 0, 0).ok()?.reply().ok()?;
        let outer = connection.get_geometry(frame).ok()?.reply().ok()?;
        Some((i32::from(content.dst_x - outer.x), i32::from(content.dst_y - outer.y)))
    }
}

impl Frames {
    /// What to take off the content's position of `window` to get the
    /// position to save, in logical pixels; `None` off X11 and when the
    /// server does not answer.
    pub(crate) fn offset(&mut self, window: &Window) -> Option<(f64, f64)> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let id = match handle.as_raw() {
            RawWindowHandle::Xcb(handle) => handle.window.get(),
            _ => return None,
        };
        let x11 = self.0.get_or_insert_with(X11::open).as_ref()?;
        let (left, top) = x11.offset(id)?;
        let scale = f64::from(window.scale_factor());
        Some((f64::from(left + CREATION_SHIFT) / scale, f64::from(top) / scale))
    }
}
