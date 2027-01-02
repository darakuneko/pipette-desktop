// SPDX-License-Identifier: GPL-2.0-or-later
//! Giving the free memory of the heap back to the system.

/// Returns what the heap holds but does not use to the system.
pub fn trim_heap() {
    // SAFETY: malloc_trim may be called at any time from any thread; it gives
    // back free memory only.
    unsafe { libc::malloc_trim(0) };
}
