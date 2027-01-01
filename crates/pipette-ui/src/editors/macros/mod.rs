// SPDX-License-Identifier: GPL-2.0-or-later
//! The macro editor: the macro dialog and what it shows.

mod dialog;
pub mod draft;
pub mod json;
pub mod recorder;
pub mod session;

pub use dialog::{MacroDialog, MacroDialogEvent, MacroDialogProps};
