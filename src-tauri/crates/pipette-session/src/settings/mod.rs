// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings of a keyboard: how they are read, patched and held.

mod book;
mod queue;
mod store;
mod values;

pub(crate) use book::SettingsBook;
pub use queue::KeyQueue;
pub use store::{MAX_PATCH_ATTEMPTS, NewFileDefaults, PatchError, patch_settings_file, read_settings_values};
pub use values::{AnalyzeUpdate, KeyboardSettings, ReloadHold, SettingsChange, app_defaults};
