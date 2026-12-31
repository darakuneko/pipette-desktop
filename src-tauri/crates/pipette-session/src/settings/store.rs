// SPDX-License-Identifier: GPL-2.0-or-later
//! Patching a keyboard's settings file (`src/tauri-shim/api/settings.ts`):
//! read with the etag, change, and write naming that etag. A file a sync merge
//! changed in between answers `Conflict` and the patch starts over, so the
//! merge is never overwritten.

use pipette_entry_store::is_safe_path_segment;
use pipette_js_json::{Object, Value};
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
/// object. Values this version cannot read are among them. A file that cannot
/// be read is an error, not one that is not there.
pub fn read_settings_values(files: &dyn KeyboardFiles, uid: &str) -> Result<Option<PipetteSettings>, String> {
    if !is_safe_path_segment(uid) {
        return Ok(None);
    }
    let file = files.read_settings(uid)?;
    Ok(file.content.as_deref().and_then(parse_pipette_settings))
}

/// A file written in place of one that held no settings carries the names of
/// the fields changed since and the time of the last change, and no
/// `_updatedAt`, until the sync merge has put them on Drive's settings
/// (pipette-sync). The marker counts only without that time: a version that
/// does not know it writes one and keeps the marker.
const AFTER_DAMAGE: &str = "_afterDamage";

/// The marker of `content` as it stands, empty for a damaged file: `None` for
/// a file that holds the stored settings.
fn after_damage(content: Option<&str>) -> Option<Object> {
    let Some(settings) = parse_pipette_settings(content?) else { return Some(Object::new()) };
    if settings.get("_updatedAt").is_some() {
        return None;
    }
    let marker = settings.get(AFTER_DAMAGE)?.as_object()?;
    matches!(marker.get("fields"), Some(Value::Array(_))).then(|| marker.clone())
}

/// The fields `patch` changes, a sub-field of `analyze` as `analyze.<name>`.
fn changed_names(patch: &Object) -> Vec<Value> {
    let mut names = Vec::new();
    for (key, value) in patch.iter() {
        let key = key.to_string_lossy();
        match value {
            _ if key == "_rev" => {}
            Value::Object(sub) if key == "analyze" => {
                names.extend(
                    sub.keys().map(|k| Value::from(format!("analyze.{}", k.to_string_lossy()).as_str())),
                );
            }
            _ => names.push(Value::from(&*key)),
        }
    }
    names
}

/// `text`, a file as it is to be written. When it replaces a damaged file
/// (`marker` is given), it names what `marker` named and `changed` in place of
/// its time; otherwise it has no marker.
fn marked(text: String, marker: Option<Object>, changed: Vec<Value>) -> String {
    let Ok(Value::Object(mut settings)) = pipette_js_json::parse(&text) else { return text };
    let Some(mut marker) = marker else {
        if !settings.contains_key(AFTER_DAMAGE) {
            return text;
        }
        settings.remove(AFTER_DAMAGE);
        return pipette_js_json::stringify(&Value::Object(settings));
    };
    let mut named = match marker.get("fields") {
        Some(Value::Array(named)) => named.clone(),
        _ => Vec::new(),
    };
    for name in changed {
        if !named.contains(&name) {
            named.push(name);
        }
    }
    marker.insert("fields", Value::Array(named));
    if let Some(at) = settings.remove("_updatedAt") {
        marker.insert("at", at);
    }
    settings.insert(AFTER_DAMAGE, Value::Object(marker));
    pipette_js_json::stringify(&Value::Object(settings))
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
    // Set once an attempt read a file without the stored settings, a damaged
    // or an unmerged one.
    let mut without_stored = false;
    for _ in 0..MAX_PATCH_ATTEMPTS {
        let file = files.read_settings(uid).map_err(PatchError::Io)?;
        let marker = after_damage(file.content.as_deref());
        // The merge has landed since: maps written whole were made without
        // what it brought, so they are added to it.
        let change =
            if without_stored && marker.is_none() { change.clone().on_stored() } else { change.clone() };
        without_stored |= marker.is_some();
        let mut changed = Vec::new();
        let text = patch_settings_text(
            file.content.as_deref(),
            || defaults.settings(),
            |base| {
                let patch = change.patch_for(base);
                changed = changed_names(&patch);
                patch
            },
            now,
        )
        .map_err(|_| PatchError::Invalid)?;
        let text = marked(text, marker, changed);
        match files.write_settings(uid, &text, &file.etag).map_err(PatchError::Io)? {
            WriteOutcome::Written => return Ok(()),
            WriteOutcome::Conflict => {}
        }
    }
    log::error!("The settings of {uid} changed during each of {MAX_PATCH_ATTEMPTS} writes");
    Err(PatchError::KeptChanging)
}
