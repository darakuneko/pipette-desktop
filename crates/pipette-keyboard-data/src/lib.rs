// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved keyboard files and their rules: `.pipette` and `.vil` files,
//! favorites, macros, a keyboard's settings file, `keymap.c` and CSV.
//!
//! Files are read and written as the TypeScript of the web app does, byte for
//! byte: JSON goes through `pipette-js-json`, and files are kept as the parsed
//! objects, so that unknown properties and the property order stay. It
//! differs where the TypeScript loses data: applying a file ([`apply`]),
//! reading one ([`read_layout`]) and the names of a vial-gui file
//! ([`vial_gui_names`]).
//! Nothing here touches files or devices: functions take and return text and
//! values, and applying a file gives a list of writes.
//!
//! Functions that name keycodes take the [`KeycodeTable`] of the keyboard on
//! screen; an export of a saved snapshot takes one built from the snapshot
//! ([`keymap_c_table_for_file`], [`vial_gui_table_for_file`]), and a favorite
//! export or import uses its own, without a keyboard.
//!
//! [`KeycodeTable`]: pipette_keycodes::KeycodeTable

pub mod apply;
pub mod csv_export;
pub mod device_prefs;
pub mod entries;
pub mod favorite_data;
pub mod favorite_transfer;
pub mod favorite_types;
pub mod file_export;
mod js;
pub mod json_entry_serializers;
pub mod keyboard_data;
pub mod keymap_export;
pub mod lighting_effects;
pub mod load_file;
pub mod macros;
pub mod pipette_settings;
pub mod qmk_settings;
pub mod read_layout;
pub mod snapshot_filename;
mod vial_gui_dialect;
pub mod vial_gui_names;
pub mod vil_compat;
pub mod vil_file;
pub mod vil_macros;
pub mod vil_protocol;

pub use apply::{
    ApplyError, ApplyPlan, DeviceWrite, LayoutFile, Place, SkipReason, Skipped, needs_unlock,
    plan_apply_vil_file,
};
pub use device_prefs::{DevicePrefsDefaults, ValidatedPrefs, validate_ipc_prefs};
pub use favorite_types::FavoriteType;
pub use keyboard_data::KeyboardData;
pub use load_file::{
    LoadFileError, LoadedFile, keymap_c_table_for_file, load_pipette_file, vial_gui_table_for_file,
};
pub use macros::MacroAction;
pub use pipette_settings::{InvalidSettings, PipetteSettings, patch_settings_text};
pub use read_layout::{LayoutFileError, read_layout_file};
pub use vil_file::{VILFILE_CURRENT_VERSION, VilFile, VilParseError};
