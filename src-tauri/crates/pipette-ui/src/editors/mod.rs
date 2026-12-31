// SPDX-License-Identifier: GPL-2.0-or-later
//! The editors of the keyboard's dynamic entries and macros: the Tap Dance,
//! Combo, Key Override and Alt Repeat Key dialogs, the macro editor and their
//! JSON editors.
//!
//! What they decide is in [`model`], without GPUI. The views take plain data
//! and send events; no view reads a device or a store.

mod dialog;
pub mod json;
mod keycode_names;
pub mod macros;
pub mod model;

pub use dialog::{EntryDialog, EntryDialogEvent, EntryDialogProps};
