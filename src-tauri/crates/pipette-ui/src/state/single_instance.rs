// SPDX-License-Identifier: GPL-2.0-or-later
//! One running instance: a second start asks the first to show its window and
//! ends. On Linux the instance is the owner of [`NAME`] on the session bus,
//! with the interface the Tauri app serves there, so either app hands over to
//! the other. The userData directory has a lock of its own.
//!
//! macOS hands a second launch of an app bundle to the running one itself
//! (the reopen event); on Windows a second start is refused by the lock.

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
pub use linux::{Bus, Claim, NAME, SingleInstance, claim};
