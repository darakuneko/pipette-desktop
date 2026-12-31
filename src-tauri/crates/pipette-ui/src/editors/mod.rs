// SPDX-License-Identifier: GPL-2.0-or-later
//! The editors of the keyboard's dynamic entries: the Tap Dance, Combo, Key
//! Override and Alt Repeat Key dialogs.
//!
//! What they decide is in [`model`], without GPUI. The views take plain data
//! and send events; no view reads a device or a store.

mod dialog;
pub mod model;

pub use dialog::{EntryDialog, EntryDialogEvent, EntryDialogProps};
