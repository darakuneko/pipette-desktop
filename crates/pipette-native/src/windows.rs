// SPDX-License-Identifier: GPL-2.0-or-later
//! The Win32 calls. The opacity makes the window a layered window once and
//! sets its alpha; the aspect ratio fits the rectangle of every `WM_SIZING`
//! (the user's drags only) to it; the minimum size answers
//! `WM_GETMINMAXINFO`. All three live in subclass procedures
//! (comctl32's `SetWindowSubclass`), installed on the window's own thread
//! and removed when the window goes (`WM_NCDESTROY`):
//!
//! - the layered one adds `WS_EX_LAYERED` back to every new extended style:
//!   whatever rewrites the style from flags of its own would drop the bit
//!   and with it the alpha;
//! - the aspect one carries the ratio in its reference data (the bits of an
//!   `f32`, the precision Chromium keeps the ratio in), so it needs no
//!   allocation; it reads the frame and the minimum and maximum sizes of
//!   the window at each `WM_SIZING`;
//! - the minimum size one carries the width and height of the content in
//!   logical pixels in its reference data, 16 bits each, and turns them into
//!   the window's pixels at each message, since a window moves between
//!   screens of different scales.

use std::ptr;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetClientRect, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HWND_NOTOPMOST,
    HWND_TOPMOST, IsIconic, IsWindow, LWA_ALPHA, MINMAXINFO, SPI_GETCLIENTAREAANIMATION, STYLESTRUCT,
    SW_HIDE, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW,
    SetLayeredWindowAttributes, SetWindowLongW, SetWindowPos, ShowWindow, SystemParametersInfoW,
    USER_DEFAULT_SCREEN_DPI, WM_GETMINMAXINFO, WM_NCDESTROY, WM_SIZING, WM_STYLECHANGING, WS_EX_LAYERED,
};

use crate::Error;
use crate::aspect::{self, Bounds, Edge, Extent};

/// The ids of the subclass procedures on a window.
const LAYERED_ID: usize = 1;
const ASPECT_ID: usize = 2;
const MIN_SIZE_ID: usize = 3;

/// The window of `window`, when the calling thread owns it.
fn hwnd(window: &impl HasWindowHandle) -> Result<HWND, Error> {
    let handle = window.window_handle().map_err(|err| Error::NoHandle(err.to_string()))?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err(Error::WrongHandle("Win32"));
    };
    let hwnd = handle.hwnd.get() as HWND;
    // SAFETY: GetWindowThreadProcessId only reads which thread owns `hwnd`
    // and answers 0 for a handle that is no window; a null process id
    // pointer asks for no process id.
    let owner = unsafe { GetWindowThreadProcessId(hwnd, ptr::null_mut()) };
    // SAFETY: GetCurrentThreadId has no preconditions.
    let current = unsafe { GetCurrentThreadId() };
    if owner == 0 || owner != current {
        return Err(Error::WrongThread);
    }
    Ok(hwnd)
}

fn last_error(call: &'static str) -> Error {
    // SAFETY: GetLastError has no preconditions.
    Error::Os { call, code: unsafe { GetLastError() } }
}

/// The extended style of `hwnd`, a window of this thread.
fn ex_style(hwnd: HWND) -> u32 {
    // SAFETY: reading a window long of a window this thread owns has no
    // other precondition; a failure reads 0.
    unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 }
}

/// Windows calls it "Animation effects".
pub(crate) fn reduced_motion() -> Result<bool, Error> {
    let mut animations: windows_sys::core::BOOL = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes a BOOL to the pointer, which
    // is to a local, during the call only.
    let read =
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animations).cast(), 0) };
    if read == 0 {
        return Err(last_error("SystemParametersInfoW"));
    }
    Ok(animations == 0)
}

pub(crate) fn set_always_on_top(window: &impl HasWindowHandle, on: bool) -> Result<(), Error> {
    let hwnd = hwnd(window)?;
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: `hwnd` is a window of this thread (checked above); with
    // SWP_NOMOVE and SWP_NOSIZE the position and size are ignored.
    let moved = unsafe { SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    if moved == 0 {
        return Err(last_error("SetWindowPos"));
    }
    Ok(())
}

pub(crate) fn window_visibility(window: &impl HasWindowHandle) -> Result<Box<dyn Fn(bool) -> bool>, Error> {
    let hwnd = hwnd(window)?;
    // The closure holds a raw pointer, so it stays on this thread.
    Ok(Box::new(move |visible| {
        // SAFETY: IsWindow and IsIconic only ask, and ShowWindow is called
        // on a window that exists, on the thread that owns it (checked above).
        unsafe {
            if IsWindow(hwnd) == 0 {
                return false;
            }
            let command = match (visible, IsIconic(hwnd) != 0) {
                (false, _) => SW_HIDE,
                (true, true) => SW_RESTORE,
                (true, false) => SW_SHOW,
            };
            // Its result is the visibility before, not an error: a window
            // that exists is shown and hidden.
            ShowWindow(hwnd, command);
        }
        true
    }))
}

pub(crate) fn set_opacity(window: &impl HasWindowHandle, opacity: f64) -> Result<(), Error> {
    let hwnd = hwnd(window)?;
    let alpha = crate::alpha_byte(opacity);
    let style = ex_style(hwnd);
    // An opaque window that is not layered yet looks the same as a layered
    // one at 255; it stays a plain window.
    if style & WS_EX_LAYERED == 0 && alpha == u8::MAX {
        return Ok(());
    }
    // Whoever layered the window before, from now on the opacity needs the
    // layering, so the procedure keeping it goes on every time (installing
    // it again changes nothing).
    // SAFETY: `hwnd` is a window of this thread (checked above), as
    // SetWindowSubclass requires; `keep_layered` matches SUBCLASSPROC.
    if unsafe { SetWindowSubclass(hwnd, Some(keep_layered), LAYERED_ID, 0) } == 0 {
        return Err(last_error("SetWindowSubclass"));
    }
    if style & WS_EX_LAYERED == 0 {
        // SAFETY: sets only the extended style of a window of this thread;
        // the window's procedures receive WM_STYLECHANGING / WM_STYLECHANGED
        // on this thread before it returns.
        unsafe { SetWindowLongW(hwnd, GWL_EXSTYLE, (style | WS_EX_LAYERED) as i32) };
        if ex_style(hwnd) & WS_EX_LAYERED == 0 {
            return Err(last_error("SetWindowLongW"));
        }
    }
    // SAFETY: `hwnd` is a layered window of this thread; the color key is
    // unused with LWA_ALPHA alone.
    if unsafe { SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA) } == 0 {
        return Err(last_error("SetLayeredWindowAttributes"));
    }
    Ok(())
}

pub(crate) fn set_content_aspect_ratio(
    window: &impl HasWindowHandle,
    ratio: Option<f64>,
) -> Result<(), Error> {
    let hwnd = hwnd(window)?;
    match ratio.map(|ratio| ratio as f32).filter(|ratio| ratio.is_finite() && *ratio > 0.0) {
        Some(ratio) => {
            // SAFETY: `hwnd` is a window of this thread (checked above), as
            // SetWindowSubclass requires; installing the procedure again
            // with the same id only replaces its reference data.
            let installed =
                unsafe { SetWindowSubclass(hwnd, Some(fit_to_ratio), ASPECT_ID, ratio.to_bits() as usize) };
            if installed == 0 {
                return Err(last_error("SetWindowSubclass"));
            }
        }
        None => {
            // SAFETY: as above; removing a procedure that is not installed
            // answers FALSE and changes nothing.
            unsafe { RemoveWindowSubclass(hwnd, Some(fit_to_ratio), ASPECT_ID) };
        }
    }
    Ok(())
}

pub(crate) fn set_content_min_size(
    window: &impl HasWindowHandle,
    width: u16,
    height: u16,
) -> Result<(), Error> {
    let hwnd = hwnd(window)?;
    let data = (usize::from(width) << 16) | usize::from(height);
    // SAFETY: as in `set_content_aspect_ratio`.
    if unsafe { SetWindowSubclass(hwnd, Some(answer_min_size), MIN_SIZE_ID, data) } == 0 {
        return Err(last_error("SetWindowSubclass"));
    }
    Ok(())
}

/// Answers `WM_GETMINMAXINFO` with the minimum size in `data`, and with the
/// rest as the window's own procedure does.
///
/// # Safety
///
/// Only the system calls it, as the subclass procedure of a window, with
/// the arguments of a message of that window.
unsafe extern "system" fn answer_min_size(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    if message == WM_NCDESTROY {
        // SAFETY: removes this procedure from its own window, on the
        // window's thread, as the subclass documentation advises for
        // WM_NCDESTROY.
        unsafe { RemoveWindowSubclass(hwnd, Some(answer_min_size), id) };
    }
    // SAFETY: passes the message on to the next procedure of the chain,
    // from within a subclass procedure.
    let answer = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
    if message == WM_GETMINMAXINFO
        && lparam != 0
        && let Some(frame) = frame_of(hwnd)
    {
        // SAFETY: `hwnd` is the window whose message is being handled; 0
        // stands for a window without a DPI.
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(USER_DEFAULT_SCREEN_DPI);
        let pixels =
            |logical: usize| (logical as u64 * u64::from(dpi)).div_ceil(USER_DEFAULT_SCREEN_DPI.into());
        // SAFETY: for WM_GETMINMAXINFO, lParam points to a MINMAXINFO the
        // window procedures fill in for the length of the call.
        let info = unsafe { &mut *(lparam as *mut MINMAXINFO) };
        info.ptMinTrackSize.x = pixels(data >> 16 & 0xffff) as i32 + frame.width;
        info.ptMinTrackSize.y = pixels(data & 0xffff) as i32 + frame.height;
    }
    answer
}

/// Keeps `WS_EX_LAYERED` in every extended style the window is given.
///
/// # Safety
///
/// Only the system calls it, as the subclass procedure of a window, with
/// the arguments of a message of that window.
unsafe extern "system" fn keep_layered(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    if message == WM_STYLECHANGING && wparam as i32 == GWL_EXSTYLE && lparam != 0 {
        // SAFETY: for WM_STYLECHANGING, lParam points to the STYLESTRUCT of
        // the change, which the window procedures may edit for the length
        // of the call.
        let change = unsafe { &mut *(lparam as *mut STYLESTRUCT) };
        change.styleNew |= WS_EX_LAYERED;
    }
    if message == WM_NCDESTROY {
        // SAFETY: removes this procedure from its own window, on the
        // window's thread, as the subclass documentation advises for
        // WM_NCDESTROY.
        unsafe { RemoveWindowSubclass(hwnd, Some(keep_layered), id) };
    }
    // SAFETY: passes the message on, unchanged but for the style above, to
    // the next procedure of the chain, from within a subclass procedure.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// Fits the rectangle of each `WM_SIZING` to the ratio in `data`.
///
/// # Safety
///
/// Only the system calls it, as the subclass procedure of a window, with
/// the arguments of a message of that window.
unsafe extern "system" fn fit_to_ratio(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    if message == WM_SIZING
        && lparam != 0
        && let Some(edge) = Edge::from_wmsz(wparam)
        && let Some((margin, min_size, max_size)) = frame_and_track_sizes(hwnd)
    {
        // SAFETY: for WM_SIZING, lParam points to the window rectangle of
        // the drag, which the window procedures may change for the length
        // of the call.
        let rect = unsafe { &mut *(lparam as *mut RECT) };
        let ratio = f32::from_bits(data as u32);
        let bounds = Bounds { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom };
        let fitted = aspect::fit(edge, ratio, min_size, max_size, margin, bounds);
        *rect = RECT { left: fitted.left, top: fitted.top, right: fitted.right, bottom: fitted.bottom };
    }
    if message == WM_NCDESTROY {
        // SAFETY: removes this procedure from its own window, on the
        // window's thread, as the subclass documentation advises for
        // WM_NCDESTROY.
        unsafe { RemoveWindowSubclass(hwnd, Some(fit_to_ratio), id) };
    }
    // SAFETY: passes the message on to the next procedure of the chain,
    // from within a subclass procedure.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// The frame of `hwnd` (window minus client size) in physical pixels.
fn frame_of(hwnd: HWND) -> Option<Extent> {
    let mut window = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut client = window;
    // SAFETY: both pointers are to RECTs on this stack frame, written
    // during the calls only; `hwnd` is the window whose message is being
    // handled, on its own thread.
    let read = unsafe { GetWindowRect(hwnd, &mut window) != 0 && GetClientRect(hwnd, &mut client) != 0 };
    read.then(|| Extent {
        width: (window.right - window.left) - (client.right - client.left),
        height: (window.bottom - window.top) - (client.bottom - client.top),
    })
}

/// The frame of `hwnd` ([`frame_of`]) and its minimum and
/// maximum tracking sizes as its window procedure answers `WM_GETMINMAXINFO`
/// (zero for a size it does not set), in physical pixels.
fn frame_and_track_sizes(hwnd: HWND) -> Option<(Extent, Extent, Extent)> {
    let margin = frame_of(hwnd)?;
    let zero = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    let mut info = MINMAXINFO {
        ptReserved: zero,
        ptMaxSize: zero,
        ptMaxPosition: zero,
        ptMinTrackSize: zero,
        ptMaxTrackSize: zero,
    };
    // SAFETY: WM_GETMINMAXINFO takes a pointer to a MINMAXINFO, which
    // lives on this stack frame for the whole synchronous call; the message
    // goes to the window's own procedures on this thread.
    unsafe { SendMessageW(hwnd, WM_GETMINMAXINFO, 0, &mut info as *mut MINMAXINFO as LPARAM) };
    let extent = |point: windows_sys::Win32::Foundation::POINT| Extent {
        width: point.x.max(0),
        height: point.y.max(0),
    };
    Some((margin, extent(info.ptMinTrackSize), extent(info.ptMaxTrackSize)))
}
