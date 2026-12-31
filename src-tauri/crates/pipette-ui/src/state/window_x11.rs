// SPDX-License-Identifier: GPL-2.0-or-later
//! What the view-only window of the typing test needs of an X11 window,
//! which GPUI has no calls for: its size and place, the minimum size and
//! aspect ratio the window manager keeps the user's resizes to (ICCCM
//! `WM_NORMAL_HINTS`), and keeping it above the other windows (EWMH
//! `_NET_WM_STATE_ABOVE`). Positions and sizes are in the screen's pixels.

use x11rb::connection::Connection as _;
use x11rb::errors::ReplyError;
use x11rb::properties::{AspectRatio, WmSizeHints};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, Window as XWindow,
};
use x11rb::rust_connection::RustConnection;

use super::window_geometry::Hints;

/// The parts of an aspect ratio are whole numbers; this many make one.
const ASPECT_UNIT: i32 = 10_000;
/// `_NET_WM_STATE` actions of EWMH.
const STATE_REMOVE: u32 = 0;
const STATE_ADD: u32 = 1;
/// The source of a request made by an application.
const FROM_APPLICATION: u32 = 1;

pub struct X11Window {
    connection: RustConnection,
    root: XWindow,
    window: XWindow,
    state: Atom,
    above: Atom,
    extents: Atom,
}

/// The place of the window's frame and the size of its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

fn text(err: impl std::fmt::Display) -> String {
    err.to_string()
}

fn atom(connection: &RustConnection, name: &[u8]) -> Result<Atom, ReplyError> {
    Ok(connection.intern_atom(false, name)?.reply()?.atom)
}

impl X11Window {
    /// The window `window` of the server `display`, or of `DISPLAY`.
    pub fn open(display: Option<&str>, window: XWindow) -> Result<Self, String> {
        let (connection, screen) = x11rb::connect(display).map_err(text)?;
        let root = connection.setup().roots.get(screen).ok_or("no screen")?.root;
        let state = atom(&connection, b"_NET_WM_STATE").map_err(text)?;
        let above = atom(&connection, b"_NET_WM_STATE_ABOVE").map_err(text)?;
        let extents = atom(&connection, b"_NET_FRAME_EXTENTS").map_err(text)?;
        Ok(Self { connection, root, window, state, above, extents })
    }

    /// Sends what was asked and waits until the server has read it. A
    /// connection is opened for a call or two and closed, and a server may
    /// drop what it has not read from a connection that closes, so a flush
    /// alone loses requests. The reply to any request shows that those before
    /// it were read.
    fn sync(&self) -> Result<(), String> {
        self.connection.get_input_focus().map_err(text)?.reply().map(drop).map_err(text)
    }

    /// Where the frame is and how large the content is.
    pub fn place(&self) -> Result<Place, String> {
        let size = self.connection.get_geometry(self.window).map_err(text)?.reply().map_err(text)?;
        let at = self
            .connection
            .translate_coordinates(self.window, self.root, 0, 0)
            .map_err(text)?
            .reply()
            .map_err(text)?;
        // Where the window manager says how wide its frame is.
        let declared = self
            .connection
            .get_property(false, self.window, self.extents, AtomEnum::CARDINAL, 0, 4)
            .map_err(text)?
            .reply()
            .map_err(text)?;
        let declared: Vec<u32> = declared.value32().map(Iterator::collect).unwrap_or_default();
        let (left, top) = match declared[..] {
            [left, _, top, _] => (i32::try_from(left).unwrap_or(0), i32::try_from(top).unwrap_or(0)),
            _ => (0, 0),
        };
        Ok(Place {
            x: i32::from(at.dst_x) - left,
            y: i32::from(at.dst_y) - top,
            width: size.width.into(),
            height: size.height.into(),
        })
    }

    /// Moves the frame to `place` and gives the content its size.
    pub fn set_place(&self, place: Place) -> Result<(), String> {
        let values = ConfigureWindowAux::new()
            .x(place.x)
            .y(place.y)
            .width(place.width.max(1))
            .height(place.height.max(1));
        self.connection.configure_window(self.window, &values).map_err(text)?;
        self.sync()
    }

    /// Sets the minimum size and aspect ratio of `hints`, keeping the other
    /// size hints the window has.
    pub fn set_hints(&self, hints: Hints, scale: f64) -> Result<(), String> {
        let current = WmSizeHints::get_normal_hints(&self.connection, self.window)
            .map_err(text)?
            .reply()
            .map_err(text)?;
        let mut next = current.unwrap_or_default();
        let pixels = |side: i32| (f64::from(side) * scale).round() as i32;
        next.min_size = hints.min_size.map(|(width, height)| (pixels(width), pixels(height)));
        next.aspect = hints.aspect.map(|ratio| {
            let numerator = (ratio * f64::from(ASPECT_UNIT)).round() as i32;
            let ratio = AspectRatio { numerator, denominator: ASPECT_UNIT };
            (ratio, ratio)
        });
        // The ratio applies to the size less this one.
        next.base_size = hints.aspect.map(|_| (0, 0));
        next.set_normal_hints(&self.connection, self.window).map_err(text)?;
        self.sync()
    }

    /// Asks the window manager to keep the window above the others, or not
    /// to; a window not shown yet has the state written on it.
    pub fn set_above(&self, above: bool) -> Result<(), String> {
        let action = if above { STATE_ADD } else { STATE_REMOVE };
        let message = ClientMessageEvent::new(
            32,
            self.window,
            self.state,
            [action, self.above, 0, FROM_APPLICATION, 0],
        );
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.connection.send_event(false, self.root, mask, message).map_err(text)?;
        self.sync()
    }
}
