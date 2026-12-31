// SPDX-License-Identifier: GPL-2.0-or-later
//! The scan code and virtual key of the key message a thread is handling. A window procedure
//! gets it with the message, but a toolkit that passes on the character only
//! drops it, and no later call gives it back. A keyboard hook on the thread
//! sees each key message as it is taken off the queue, before it is handled.

use std::cell::Cell;
use std::ptr;

use windows_sys::Win32::Foundation::{GetLastError, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, SetWindowsHookExW, WH_KEYBOARD,
};

use crate::{Error, scan_code};

thread_local! {
    /// The virtual key and scan code of the last key message.
    static LAST: Cell<Option<(u16, u32)>> = const { Cell::new(None) };
    static WATCHING: Cell<bool> = const { Cell::new(false) };
}

/// Notes the virtual key and scan code of a key message taken off the queue (`HC_ACTION`; one
/// only looked at is left out) and passes the message on.
unsafe extern "system" fn note_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        LAST.set(Some((wparam as u16, scan_code(lparam))));
    }
    // SAFETY: the hook's own arguments are passed on as they came; the first
    // argument is ignored by the system.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

pub(crate) fn watch_keys() -> Result<(), Error> {
    if WATCHING.get() {
        return Ok(());
    }
    // SAFETY: GetCurrentThreadId has no preconditions.
    let thread = unsafe { GetCurrentThreadId() };
    // SAFETY: `note_key` has the signature of a keyboard hook and lives as
    // long as the program. A hook on a thread of this process needs no module
    // handle. The system removes it when the thread ends.
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD, Some(note_key), ptr::null_mut(), thread) };
    if hook.is_null() {
        // SAFETY: GetLastError has no preconditions.
        return Err(Error::Os { call: "SetWindowsHookExW", code: unsafe { GetLastError() } });
    }
    WATCHING.set(true);
    Ok(())
}

pub(crate) fn last_key_code() -> Option<u32> {
    LAST.get().map(|(_, scan)| scan)
}

/// The virtual key and scan code of the key message being handled.
pub(crate) fn last_key() -> Option<(u16, u32)> {
    LAST.get()
}
