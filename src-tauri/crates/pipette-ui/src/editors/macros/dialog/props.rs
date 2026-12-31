// SPDX-License-Identifier: GPL-2.0-or-later
//! What the macro dialog takes and reports.

use std::sync::Arc;

use gpui_kit::AnyView;

use crate::editors::macros::draft::MacroWrite;
use crate::picker::PickerProps;

#[derive(Clone)]
pub struct MacroDialogProps {
    /// Changes with another keyboard or connection, whose macros are other
    /// macros.
    pub session: u64,
    /// The macro the dialog is open on.
    pub index: usize,
    /// How many macros the keyboard has.
    pub count: usize,
    /// The size of the macro memory in bytes.
    pub buffer_size: usize,
    pub vial_protocol: i32,
    /// The macro memory as the keyboard holds it.
    pub buffer: Arc<[f64]>,
    /// The picker's keycodes, view and tiles.
    pub picker: PickerProps,
    /// The layers offered to LT and LM in the popover.
    pub layers: u32,
    /// A single click picks.
    pub quick_select: bool,
    /// A pick moves on to the next keycode.
    pub auto_advance: bool,
    pub unlocked: bool,
    /// A keyboard from a file: its macros have no favorites, and their length
    /// is not limited.
    pub dummy: bool,
    /// The column of the macro favorites.
    pub favorites: Option<AnyView>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MacroDialogEvent {
    Save(MacroWrite),
    UnlockRequired,
    Close,
    /// The edited macro or whether it may be kept as a favorite changed.
    Changed,
}
