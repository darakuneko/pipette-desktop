// SPDX-License-Identifier: GPL-2.0-or-later
//! The merge of a keyboard's settings file: last writer wins on the
//! file's `_updatedAt`, under the uid's lock (the lock the settings writes
//! of the app take too, which check the file's etag before they write). A
//! local file that holds no JSON object counts as older than any settings
//! object, is set aside before it is replaced and is never sent; one that
//! cannot be read fails the unit. A file written in place of a damaged one is
//! not compared by time but merged (`after_damage.rs`).

use std::io;
use std::path::Path;

use pipette_entry_store::{IndexFile, read_index_file, set_aside_invalid_index};
use pipette_js_json::{Object, Value};
use pipette_keyboard_stores::StoreContext;
use pipette_time::date_value_ms;

use super::after_damage::{MARKER, merged, settled};
use super::{MergeEnv, MergeError, prop};

/// The time of `value` in ms, 0 for a missing, falsy or invalid one, so a
/// corrupt time always loses.
fn safe_timestamp(value: Option<&Value>) -> f64 {
    value.filter(|v| v.is_truthy()).and_then(date_value_ms).unwrap_or(0.0)
}

/// What `fs.writeFile` writes for a value that is not a string: an array is
/// an iterable whose items are written one after another, a string item as
/// its UTF-8; any other item, and any other value, is a TypeError (the
/// temporary file is removed, so nothing is written). Node writes the bytes
/// of an array item or of an object item with a `length`; those fail here
/// instead, which only text no device writes can reach.
pub(super) fn written_bytes(value: &Value) -> Result<Vec<u8>, MergeError> {
    let refuse =
        || MergeError::Type("The \"data\" argument must be of type string or an instance of Buffer".into());
    let Value::Array(items) = value else { return Err(refuse()) };
    let mut out = Vec::new();
    for item in items {
        let Value::String(s) = item else { return Err(refuse()) };
        out.extend_from_slice(s.to_string_lossy().as_bytes());
    }
    Ok(out)
}

fn write_settings(path: &Path, settings: Object) -> io::Result<()> {
    pipette_fs::write_file_atomic(path, pipette_js_json::stringify(&Value::Object(settings)).as_bytes())
}

/// A file written in place of a damaged one, for which Drive holds nothing:
/// it is the stored settings from here on. Does nothing to any other file.
pub(crate) fn settle(ctx: &StoreContext, uid: &str) -> io::Result<()> {
    let path = ctx.sync_dir().join("keyboards").join(uid).join("pipette_settings.json");
    ctx.locks().with_write_lock(uid, || match read_index_file(&path, |_| true) {
        Ok(IndexFile::Index(settings)) if matches!(settings.get(MARKER), Some(Value::Array(_))) => {
            write_settings(&path, settled(settings, ctx.now_ms()))
        }
        // One that cannot be read fails when it is sent.
        _ => Ok(()),
    })
}

pub(super) fn merge_settings(
    env: &MergeEnv<'_>,
    unit: &str,
    uid: &str,
    bundle: &Value,
) -> Result<bool, MergeError> {
    let dir = env.ctx.sync_dir().join("keyboards").join(uid);
    std::fs::create_dir_all(&dir)?;
    let files = prop(bundle, "files")?;
    let content = match files {
        None => {
            return Err(MergeError::Type(
                "Cannot read properties of undefined (reading 'pipette_settings.json')".into(),
            ));
        }
        Some(files) => prop(files, "pipette_settings.json")?,
    };
    // `JSON.parse(remoteContent)` reads `String(value)` of a value that is
    // not a string, and the winner is written as `fs.writeFile` writes it.
    let (content, bytes) = match content {
        Some(Value::String(s)) if !s.is_empty() => {
            let text = s.to_string_lossy().into_owned();
            let bytes = Ok(text.clone().into_bytes());
            (text, bytes)
        }
        // A falsy value: nothing to merge.
        None | Some(Value::Null | Value::String(_) | Value::Bool(false)) => return Ok(false),
        Some(Value::Number(n)) if *n == 0.0 || n.is_nan() => return Ok(false),
        Some(value) => (pipette_js_json::js_string(Some(value)), written_bytes(value)),
    };

    env.ctx.locks().with_write_lock(uid, || {
        let path = dir.join("pipette_settings.json");
        let found = read_index_file(&path, |_| true)
            .map_err(|err| io::Error::other(format!("{}: {err}", path.display())))?;
        let remote_settings = match pipette_js_json::parse(&content) {
            Ok(Value::Null) => {
                return Err(MergeError::Type("Cannot read properties of null (reading '_updatedAt')".into()));
            }
            Ok(Value::Object(settings)) => Some(settings),
            Ok(_) => None,
            Err(err) => return Err(MergeError::Type(format!("SyntaxError: {err}"))),
        };
        if let IndexFile::Index(settings) = &found
            && let Some(Value::Array(named)) = settings.get(MARKER)
        {
            let now = env.ctx.now_ms();
            let all = match remote_settings {
                Some(remote) => merged(remote, settings, named, now),
                None => settled(settings.clone(), now),
            };
            write_settings(&path, all)?;
            env.events.unit_applied(unit);
            return Ok(true);
        }
        let remote_is_object = remote_settings.is_some();
        let remote = remote_settings.map_or(0.0, |settings| safe_timestamp(settings.get("_updatedAt")));
        let (local, damaged) = match found {
            IndexFile::Index(settings) => (safe_timestamp(settings.get("_updatedAt")), false),
            IndexFile::Invalid => (0.0, true),
            IndexFile::Missing => (0.0, false),
        };
        if remote > local || (damaged && remote_is_object) {
            let bytes = bytes?;
            set_aside_invalid_index(&path, |_| true)?;
            pipette_fs::write_file_atomic(&path, &bytes)?;
            env.events.unit_applied(unit);
            return Ok(false);
        }
        Ok(local > remote)
    })
}
