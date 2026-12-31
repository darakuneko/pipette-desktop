// SPDX-License-Identifier: GPL-2.0-or-later
//! The keycode pickers: the tabbed picker of the keymap editor and the
//! editors' dialogs, the key popover, the key field and the pieces around
//! them.
//!
//! What they show and how they behave is decided in modules without GPUI
//! ([`content`], [`search`], [`popover_model`], [`entries`], …); the views
//! draw that and report what the user did. No view reads a device or a store.

mod bubbles;
pub mod categories;
pub mod content;
pub mod entries;
mod entry_grid;
mod field;
mod field_editor;
mod key_popover;
mod keyboard_tab;
pub mod labels;
pub mod layouts;
mod mask_pickers;
pub mod masked;
mod measured;
pub mod pack_state;
mod pack_tabs;
mod pane;
pub mod placement;
pub mod popover_model;
pub mod popover_rules;
pub mod search;
pub mod split;
mod stepped;
mod tab_bar;
pub mod tab_order;
mod vertical_text;
mod view;

pub use bubbles::{EntryBubble, EntrySource, KeycodeBubble};
pub use field::{FIELD_SIZE, FieldEvent, FieldProps, KeycodeField};
pub use field_editor::{Field, FieldEditor, FieldEditorEvent, FieldEditorProps};
pub use key_popover::{KeyPopover, KeyPopoverProps, PopoverEvent, RawAllowed};
pub use keyboard_tab::{
    DeviceRow, EntryRow, KeyboardTab, KeyboardTabEvent, KeyboardTabProps, KeymapPreview, MAX_SCALE,
    MIN_SCALE, Probe, StoredRow,
};
pub use mask_pickers::{LayerPicker, ModifierPicker};
pub use pack_tabs::{KeymapPackApplyButton, KeymapPackTabs};
pub use view::{Footer, Picker, PickerEvent, PickerProps};

/// Keeps a text on one line that ends in an ellipsis when cut. The line clamp
/// is needed inside a dialog, popover or list, whose text allows many lines
/// before it cuts.
fn one_line<E: gpui_kit::Styled>(element: E) -> E {
    element.truncate().line_clamp(1)
}
