// SPDX-License-Identifier: GPL-2.0-or-later
//! The snapshots of a keyboard: `sync/keyboards/{uid}/snapshots`, synced
//! as the unit of the same name.
//!
//! `index.json` is `{uid, entries}` written as `JSON.stringify(index, null,
//! 2)`; each body (`{device}_{ts}_{id}.pipette`) is the renderer's text as
//! it is. An index that cannot be read, is not an object, or names another
//! uid reads as empty and is replaced by the next write; one nested too
//! deeply to parse here (`JSON.parse` reads it) fails every operation
//! instead and is left as it is. Fields this build does not know, of the
//! index and of its entries, and their order survive a write.
//!
//! The writes run under the uid's write lock and move legacy body names to
//! id-carrying ones on their read of the index; a save then records the
//! device name in the keyboard names under their own lock (uid, then meta).
//! The list and the load read the index as it is.
//!
//! Every operation answers like its handler: failures are values
//! ([`SnapshotError`], whose text is the handler's `String(err)`), turned
//! into the `{success, …}` response by [`crate::response_json`].

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use pipette_entry_store::{
    Entry, EntryError, EntryGroup, EntryMutation, EntryStore, MetaGroup, OverwriteOptions,
    apply_entry_mutation, clock_ms, create_entry, is_safe_path_segment, overwrite_entry, sanitize_filename,
    set_clock, trim_js_whitespace, ts_for_filename,
};
use pipette_js_json::{JsString, Object, Value};
use pipette_time::{iso_8601_millis, iso_8601_millis_checked};

use crate::entry_files::{BodyPathError, body_path, body_path_of, entry_error_text, read_text};
use crate::keyboard_index::{self, IndexError, KeyboardIndex, write_index};
use crate::keyboard_meta::{KEYBOARD_META_SYNC_UNIT, MetaOutcome, upsert_keyboard_meta};
use crate::snapshot_filename::build_snapshot_filename;
use crate::{StoreContext, StoreError};

/// Live snapshots a keyboard may have; a save past it is refused.
pub const MAX_SNAPSHOTS_PER_KEYBOARD: usize = 30;

const STORE: EntryStore = EntryStore::Snapshots;

/// The sync unit of `uid`'s snapshots.
pub fn snapshots_sync_unit(uid: &str) -> String {
    format!("keyboards/{uid}/snapshots")
}

/// Why a snapshot operation failed. The text is what the handler answers
/// as `error`: its own messages as they are, a thrown `Error` as
/// `Error: …`. The text of a file-system error is this OS's, not Node's.
#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("Error: Invalid uid")]
    InvalidUid,
    #[error("Error: Invalid filename")]
    InvalidFilename,
    /// An entry whose `filename` is a truthy value that is not a string,
    /// which Node's `path.join` refuses.
    #[error("TypeError: The \"path\" argument must be of type string")]
    FilenameNotString,
    #[error("Entry not found")]
    NotFound,
    #[error("Entry has been deleted")]
    Deleted,
    /// An update with `migrate_from` (the v1 → v2 rewrite of a body's
    /// content) found a stored body other than `migrate_from`. Unrelated to
    /// the move of legacy body filenames.
    #[error("Entry changed since it was read")]
    Changed,
    #[error("max entries reached")]
    MaxEntries,
    #[error("Error: {0}")]
    Io(#[from] io::Error),
    #[error("{}", entry_error_text(.0))]
    Entry(#[from] EntryError),
    #[error("Error: {}: nested too deeply to read", .0.display())]
    TooDeep(PathBuf),
    /// The keyboard names could not record the device name of a save; the
    /// snapshot itself was saved.
    #[error("{}", meta_error_text(.0))]
    Meta(StoreError),
}

impl From<IndexError> for SnapshotError {
    fn from(err: IndexError) -> Self {
        match err {
            IndexError::TooDeep(path) => SnapshotError::TooDeep(path),
            IndexError::Io(err) => SnapshotError::Io(err),
        }
    }
}

impl From<BodyPathError> for SnapshotError {
    fn from(err: BodyPathError) -> Self {
        match err {
            BodyPathError::Invalid => SnapshotError::InvalidFilename,
            BodyPathError::NotString => SnapshotError::FilenameNotString,
        }
    }
}

fn meta_error_text(err: &StoreError) -> String {
    match err {
        StoreError::NullEntry(_) | StoreError::PrimitiveEntry(..) => format!("TypeError: {err}"),
        StoreError::Io(_) | StoreError::TooDeep(_) => format!("Error: {err}"),
    }
}

fn validate_uid(uid: &str) -> Result<(), SnapshotError> {
    if is_safe_path_segment(uid) { Ok(()) } else { Err(SnapshotError::InvalidUid) }
}

fn snapshot_dir(ctx: &StoreContext, uid: &str) -> PathBuf {
    ctx.sync_dir().join("keyboards").join(uid).join("snapshots")
}

fn read_index(dir: &Path, uid: &str) -> Result<KeyboardIndex, SnapshotError> {
    Ok(keyboard_index::read_index(STORE, dir, uid)?)
}

fn read_index_locked(dir: &Path, uid: &str) -> Result<KeyboardIndex, SnapshotError> {
    Ok(keyboard_index::read_index_locked(STORE, dir, uid)?)
}

fn find_entry(entries: &[Entry], id: &str) -> Option<usize> {
    keyboard_index::find_entry(entries, &JsString::from(id))
}

/// The live snapshots of `uid` (the `snapshot_store_list` command), newest first.
pub fn list_snapshots(ctx: &StoreContext, uid: &str) -> Result<Vec<Entry>, SnapshotError> {
    validate_uid(uid)?;
    let index = read_index(&snapshot_dir(ctx, uid), uid)?;
    Ok(index.entries.into_iter().filter(|entry| !entry.is_deleted()).collect())
}

/// Saves `json` as a new snapshot of `uid` (the `snapshot_store_save` command), first
/// in the index, and records `device_name` in the keyboard names. Refused
/// when the keyboard has [`MAX_SNAPSHOTS_PER_KEYBOARD`] live snapshots.
/// Returns the new entry.
pub fn save_snapshot(
    ctx: &StoreContext,
    uid: &str,
    json: &str,
    device_name: &str,
    label: &str,
    vil_version: Option<f64>,
) -> Result<Entry, SnapshotError> {
    validate_uid(uid)?;
    ctx.locks.with_write_lock(uid, || {
        let dir = snapshot_dir(ctx, uid);
        let mut index = read_index_locked(&dir, uid)?;
        let live = index.entries.iter().filter(|entry| !entry.is_deleted()).count();
        if live >= MAX_SNAPSHOTS_PER_KEYBOARD {
            return Err(SnapshotError::MaxEntries);
        }
        fs::create_dir_all(&dir)?;

        let now = ctx.now_ms();
        let id = ctx.new_id();
        let filename = build_snapshot_filename(&sanitize_filename(device_name), &ts_for_filename(now), &id);
        pipette_fs::write_file_atomic(
            &body_path_of(&dir, &filename).ok_or(SnapshotError::InvalidFilename)?,
            json.as_bytes(),
        )?;

        let entry = new_entry(&id, label, &filename, now, vil_version);
        index.entries.insert(0, entry.clone());
        write_index(&dir, index)?;
        ctx.notify(&snapshots_sync_unit(uid));
        record_device(ctx, uid, device_name)?;
        Ok(entry)
    })
}

/// Saves `json` as a new snapshot of `uid` that takes the place of `old`,
/// in one write of the index: the new entry comes first and `old` is
/// tombstoned, with the limit counted on what that leaves. A failure before
/// that write leaves `old` as it was. The new entry is linked to
/// `hub_post_id` when given. An `old` that is gone is not an error: the save
/// is then a new one. [`SnapshotError::Meta`] is answered as by
/// [`save_snapshot`], with the snapshot stored.
#[allow(clippy::too_many_arguments)]
pub fn replace_snapshot(
    ctx: &StoreContext,
    uid: &str,
    old: &str,
    json: &str,
    device_name: &str,
    label: &str,
    vil_version: Option<f64>,
    hub_post_id: Option<&str>,
) -> Result<Entry, SnapshotError> {
    validate_uid(uid)?;
    ctx.locks.with_write_lock(uid, || {
        let dir = snapshot_dir(ctx, uid);
        let mut index = read_index_locked(&dir, uid)?;
        let replaced = find_entry(&index.entries, old).filter(|&at| !index.entries[at].is_deleted());
        let live = index.entries.iter().filter(|entry| !entry.is_deleted()).count();
        if live - usize::from(replaced.is_some()) >= MAX_SNAPSHOTS_PER_KEYBOARD {
            return Err(SnapshotError::MaxEntries);
        }
        fs::create_dir_all(&dir)?;

        let now = ctx.now_ms();
        let id = ctx.new_id();
        let filename = build_snapshot_filename(&sanitize_filename(device_name), &ts_for_filename(now), &id);
        let body = body_path_of(&dir, &filename).ok_or(SnapshotError::InvalidFilename)?;
        pipette_fs::write_file_atomic(&body, json.as_bytes())?;

        let entry = new_entry(&id, label, &filename, now, vil_version);
        index.entries.insert(0, entry);
        let id = JsString::from(id.as_str());
        let changed = (|| {
            if replaced.is_some() {
                let old = JsString::from(old);
                apply_entry_mutation(&mut index.entries, &old, EntryMutation::Delete, now, |_| {})?;
            }
            if let Some(post) = hub_post_id {
                let linked = |entry: &mut Entry| entry.set("hubPostId", post);
                let hub = EntryMutation::Meta(MetaGroup::Hub);
                apply_entry_mutation(&mut index.entries, &id, hub, now, linked)?;
            }
            let entry = index.entries[0].clone();
            write_index(&dir, index)?;
            Ok::<_, SnapshotError>(entry)
        })();
        let entry = changed.inspect_err(|_| {
            // No entry names it.
            let _ = fs::remove_file(&body);
        })?;
        ctx.notify(&snapshots_sync_unit(uid));
        record_device(ctx, uid, device_name)?;
        Ok(entry)
    })
}

/// The entry of a snapshot saved at `now`.
fn new_entry(id: &str, label: &str, filename: &str, now: i64, vil_version: Option<f64>) -> Entry {
    let mut fields = Object::new();
    fields.insert("id", id.into());
    fields.insert("label", label.into());
    fields.insert("filename", filename.into());
    fields.insert("savedAt", iso_8601_millis(now).into());
    if let Some(version) = vil_version {
        fields.insert("vilVersion", version.into());
    }
    create_entry(STORE, fields, now)
}

/// Records the device name of a save in the keyboard names.
fn record_device(ctx: &StoreContext, uid: &str, device_name: &str) -> Result<(), SnapshotError> {
    let recorded = upsert_keyboard_meta(ctx, uid, &JsString::from(device_name));
    if recorded.map_err(SnapshotError::Meta)? == MetaOutcome::Upserted {
        ctx.notify(KEYBOARD_META_SYNC_UNIT);
    }
    Ok(())
}

/// The body of `uid`'s snapshot `id` (the `snapshot_store_load` command).
pub fn load_snapshot(ctx: &StoreContext, uid: &str, id: &str) -> Result<String, SnapshotError> {
    validate_uid(uid)?;
    let dir = snapshot_dir(ctx, uid);
    let index = read_index(&dir, uid)?;
    let entry = find_entry(&index.entries, id).map(|at| &index.entries[at]).ok_or(SnapshotError::NotFound)?;
    if entry.is_deleted() {
        return Err(SnapshotError::Deleted);
    }
    Ok(read_text(&body_path(&dir, entry)?)?)
}

/// Writes `json` over the body of `uid`'s snapshot `id`
/// (the `snapshot_store_update` command), with `vil_version` when given.
///
/// Without `migrate_from` this is a user save: an explicit overwrite that
/// brings a deleted entry back. With it, it is the mechanical v1 → v2
/// rewrite of a body: refused for a deleted entry and for a stored body
/// other than `migrate_from`, and the body clock moves 1 ms past its old
/// value instead of to now, so a real edit made elsewhere after that body
/// still wins.
pub fn update_snapshot(
    ctx: &StoreContext,
    uid: &str,
    id: &str,
    json: &str,
    vil_version: Option<f64>,
    migrate_from: Option<&str>,
) -> Result<(), SnapshotError> {
    validate_uid(uid)?;
    ctx.locks.with_write_lock(uid, || {
        let dir = snapshot_dir(ctx, uid);
        let mut index = read_index_locked(&dir, uid)?;
        let at = find_entry(&index.entries, id).ok_or(SnapshotError::NotFound)?;
        let entry = &index.entries[at];
        let mut next = entry.clone();
        if let Some(version) = vil_version {
            next.set("vilVersion", version);
        }
        // Checked where the handler checks it: after the deleted check of a
        // migration.
        let path = body_path(&dir, entry).map_err(SnapshotError::from);
        let updated = match migrate_from {
            Some(from) => {
                if entry.is_deleted() {
                    return Err(SnapshotError::Deleted);
                }
                let path = path?;
                if read_text(&path)? != from {
                    return Err(SnapshotError::Changed);
                }
                pipette_fs::write_file_atomic(&path, json.as_bytes())?;
                let body = clock_ms(entry.clock(EntryGroup::Body)).saturating_add(1);
                set_clock(
                    &mut next,
                    EntryGroup::Body,
                    &iso_8601_millis_checked(body).ok_or(EntryError::TimeOutOfRange)?,
                );
                next
            }
            None => {
                pipette_fs::write_file_atomic(&path?, json.as_bytes())?;
                let options = OverwriteOptions { body: true, explicit: true };
                overwrite_entry(STORE, Some(entry), next.into_object(), ctx.now_ms(), options)?
            }
        };
        index.entries[at] = updated;
        write_index(&dir, index)?;
        ctx.notify(&snapshots_sync_unit(uid));
        Ok(())
    })
}

/// A meta-only change of `uid`'s snapshot `id`: `mutate` edits the entry,
/// then `mutation` moves its clock or tombstones it.
fn change_entry(
    ctx: &StoreContext,
    uid: &str,
    id: &str,
    mutation: EntryMutation,
    mutate: impl FnOnce(&mut Entry),
) -> Result<(), SnapshotError> {
    // The handler checks the uid inside the lock; the answer is the same,
    // and an invalid uid then never takes a lock.
    validate_uid(uid)?;
    ctx.locks.with_write_lock(uid, || {
        let dir = snapshot_dir(ctx, uid);
        let mut index = read_index_locked(&dir, uid)?;
        let id = JsString::from(id);
        if apply_entry_mutation(&mut index.entries, &id, mutation, ctx.now_ms(), mutate)?.is_none() {
            return Err(SnapshotError::NotFound);
        }
        write_index(&dir, index)?;
        ctx.notify(&snapshots_sync_unit(uid));
        Ok(())
    })
}

/// Gives `uid`'s snapshot `id` the label `label` (the `snapshot_store_rename` command).
pub fn rename_snapshot(ctx: &StoreContext, uid: &str, id: &str, label: &str) -> Result<(), SnapshotError> {
    change_entry(ctx, uid, id, EntryMutation::Meta(MetaGroup::Name), |entry| entry.set("label", label))
}

/// Tombstones `uid`'s snapshot `id` (the `snapshot_store_delete` command); its body
/// stays for sync.
pub fn delete_snapshot(ctx: &StoreContext, uid: &str, id: &str) -> Result<(), SnapshotError> {
    change_entry(ctx, uid, id, EntryMutation::Delete, |_| {})
}

/// Links `uid`'s snapshot `id` to a public Hub post
/// (the `snapshot_store_set_hub_post_id` command), dropping any private link: the two
/// are exclusive. A post id that is `None` or blank once trimmed clears the
/// link instead.
pub fn set_snapshot_hub_post_id(
    ctx: &StoreContext,
    uid: &str,
    id: &str,
    hub_post_id: Option<&str>,
) -> Result<(), SnapshotError> {
    let trimmed = hub_post_id
        .map(|post_id| {
            JsString::from_utf16(trim_js_whitespace(&JsString::from(post_id).utf16_units()).to_vec())
        })
        .filter(|post_id| !post_id.is_empty());
    change_entry(ctx, uid, id, EntryMutation::Meta(MetaGroup::Hub), |entry| match trimmed {
        None => {
            entry.remove("hubPostId");
        }
        Some(post_id) => {
            entry.set("hubPostId", Value::String(post_id));
            entry.remove("hubPrivate");
        }
    })
}

/// Links `uid`'s snapshot `id` to a private Hub post
/// (the `snapshot_store_set_hub_private` command), dropping any public post id, or
/// clears the private link when `link` is `None`.
pub fn set_snapshot_hub_private(
    ctx: &StoreContext,
    uid: &str,
    id: &str,
    link: Option<Value>,
) -> Result<(), SnapshotError> {
    change_entry(ctx, uid, id, EntryMutation::Meta(MetaGroup::Hub), |entry| match link {
        None => {
            entry.remove("hubPrivate");
        }
        Some(link) => {
            entry.set("hubPrivate", link);
            entry.remove("hubPostId");
        }
    })
}
