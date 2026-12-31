// SPDX-License-Identifier: GPL-2.0-or-later
//! Patching a keyboard's settings file (`src/tauri-shim/api/settings.ts`):
//! read with the etag, change, and write naming that etag. A file a sync merge
//! changed in between answers `Conflict` and the patch starts over, so the
//! merge is never overwritten.

use pipette_entry_store::is_safe_path_segment;
use pipette_js_json::Value;
use pipette_keyboard_data::pipette_settings::{
    PipetteSettings, new_settings_base, parse_pipette_settings, patch_settings_text,
};

use super::values::SettingsChange;
use crate::ports::{KeyboardFiles, WriteOutcome};

/// Writes made before a patch gives up on a file that keeps changing.
pub const MAX_PATCH_ATTEMPTS: usize = 8;

/// The app config values a new settings file starts from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewFileDefaults {
    pub keyboard_layout: Option<Value>,
    pub auto_advance: Option<Value>,
}

impl NewFileDefaults {
    pub fn settings(&self) -> PipetteSettings {
        new_settings_base(self.keyboard_layout.as_ref(), self.auto_advance.as_ref())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PatchError {
    #[error("Invalid uid")]
    InvalidUid,
    /// The change brings in a value that does not follow its field's rule.
    #[error("Invalid settings")]
    Invalid,
    #[error("Settings changed while being written")]
    KeptChanging,
    #[error("{0}")]
    Io(String),
}

/// The settings in `uid`'s file as stored, `None` without a file that holds an
/// object. Values this version cannot read are among them.
pub fn read_settings_values(files: &dyn KeyboardFiles, uid: &str) -> Option<PipetteSettings> {
    if !is_safe_path_segment(uid) {
        return None;
    }
    let file = files.read_settings(uid).ok()?;
    parse_pipette_settings(file.content.as_deref()?)
}

/// Makes `change` to `uid`'s file as it is now.
pub fn patch_settings_file(
    files: &dyn KeyboardFiles,
    uid: &str,
    change: &SettingsChange,
    defaults: &NewFileDefaults,
    now_ms: u64,
) -> Result<(), PatchError> {
    if !is_safe_path_segment(uid) {
        return Err(PatchError::InvalidUid);
    }
    let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
    for _ in 0..MAX_PATCH_ATTEMPTS {
        let file = files.read_settings(uid).map_err(PatchError::Io)?;
        let text = patch_settings_text(
            file.content.as_deref(),
            || defaults.settings(),
            |base| change.patch_for(base),
            now,
        )
        .map_err(|_| PatchError::Invalid)?;
        match files.write_settings(uid, &text, &file.etag).map_err(PatchError::Io)? {
            WriteOutcome::Written => return Ok(()),
            WriteOutcome::Conflict => {}
        }
    }
    log::error!("The settings of {uid} changed during each of {MAX_PATCH_ATTEMPTS} writes");
    Err(PatchError::KeptChanging)
}
