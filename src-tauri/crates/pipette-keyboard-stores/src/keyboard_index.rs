// SPDX-License-Identifier: GPL-2.0-or-later
//! The index file of a keyboard's entry stores under
//! `sync/keyboards/{uid}` (the snapshots, the Analyze filters and the run
//! logs), and how it is read and written.
//!
//! `index.json` is `{uid, entries}` written as `JSON.stringify(index, null,
//! 2)`. A file that is not an object, names another uid or has no
//! `entries` list is no index of the keyboard (one naming no uid is its
//! folder's): it reads as empty, and the
//! next write sets it aside first (`pipette_entry_store::IndexFile`). A
//! file that cannot be read also reads as empty, and fails every write. One
//! nested too deeply to parse here (`JSON.parse` reads it) fails every
//! operation. Fields this build does not know, of the index and of its
//! entries, and their order survive a write.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use pipette_entry_store::{
    Entry, EntryList, EntryStore, INDEX_FILE_NAME, IndexFile, IndexFileError, migrate_body_filenames,
    normalize_entries, read_index_file, set_aside_invalid_index,
};
use pipette_js_json::{JsString, Object, Value};

/// The index file: its top-level object, whose `entries` holds the place
/// of [`Self::entries`] (the entries as v2 entries) for a write.
#[derive(Clone)]
pub(crate) struct KeyboardIndex {
    root: Object,
    pub entries: Vec<Entry>,
}

impl EntryList for KeyboardIndex {
    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn entries_mut(&mut self) -> &mut [Entry] {
        &mut self.entries
    }
}

/// Why an index could not be read.
#[derive(Debug)]
pub(crate) enum IndexError {
    /// The index file, nested too deeply to read.
    TooDeep(PathBuf),
    /// The read of the index, or the move of the legacy body names, failed.
    Io(io::Error),
}

fn empty(uid: &str) -> KeyboardIndex {
    let mut root = Object::new();
    root.insert("uid", uid.into());
    root.insert("entries", Value::Array(Vec::new()));
    KeyboardIndex { root, entries: Vec::new() }
}

/// Whether `root` is an index of the keyboard `uid`: it has an entries list
/// and names no other one. One naming none is the folder's.
fn is_index(root: &Object, uid: Option<&Value>) -> bool {
    root.get("uid").is_none_or(|own| Some(own) == uid) && matches!(root.get("entries"), Some(Value::Array(_)))
}

/// The index of `uid` in `dir` for a writer: a file that cannot be read is
/// an error, and one that is no index of `uid` reads as empty (the write
/// sets it aside).
fn read_index_strict(store: EntryStore, dir: &Path, uid: &str) -> Result<KeyboardIndex, IndexError> {
    let path = dir.join(INDEX_FILE_NAME);
    let named = Value::from(uid);
    let mut root = match read_index_file(&path, |root| is_index(root, Some(&named))) {
        Ok(IndexFile::Index(root)) => root,
        Ok(IndexFile::Missing | IndexFile::Invalid) => return Ok(empty(uid)),
        Err(IndexFileError::Io(err)) => return Err(IndexError::Io(err)),
        Err(IndexFileError::TooDeep) => return Err(IndexError::TooDeep(path)),
    };
    let entries = normalize_entries(store, root.get("entries"));
    // Holds the place of the entries, which a write puts back.
    root.insert("entries", Value::Array(Vec::new()));
    root.insert("uid", named);
    Ok(KeyboardIndex { root, entries })
}

/// The entries of the index of `uid` in `dir` for a reader that must know
/// all of them: `None` when the file cannot be read or is no index of `uid`.
/// A missing one has none.
pub(crate) fn known_entries(store: EntryStore, dir: &Path, uid: &str) -> Option<Vec<Entry>> {
    let named = Value::from(uid);
    match read_index_file(&dir.join(INDEX_FILE_NAME), |root| is_index(root, Some(&named))) {
        Ok(IndexFile::Missing) => Some(Vec::new()),
        Ok(IndexFile::Index(root)) => Some(normalize_entries(store, root.get("entries"))),
        Ok(IndexFile::Invalid) | Err(_) => None,
    }
}

/// The index of `uid` in `dir` for a reader: empty also when the file cannot
/// be read. Never write what this answers.
pub(crate) fn read_index(store: EntryStore, dir: &Path, uid: &str) -> Result<KeyboardIndex, IndexError> {
    match read_index_strict(store, dir, uid) {
        Err(IndexError::Io(_)) => Ok(empty(uid)),
        read => read,
    }
}

/// Writes `index` to `dir` (created when missing).
pub(crate) fn write_index(dir: &Path, index: KeyboardIndex) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let KeyboardIndex { mut root, entries } = index;
    let path = dir.join(INDEX_FILE_NAME);
    set_aside_invalid_index(&path, |old| is_index(old, root.get("uid")))?;
    root.insert("entries", Value::Array(entries.into_iter().map(Value::from).collect()));
    let text = pipette_js_json::stringify_with_gap(&Value::Object(root), "  ");
    pipette_fs::write_file_atomic(&path, text.as_bytes())
}

/// The index for a writer holding the uid lock, with the legacy body names
/// moved to id-carrying ones (written back when any moved).
pub(crate) fn read_index_locked(
    store: EntryStore,
    dir: &Path,
    uid: &str,
) -> Result<KeyboardIndex, IndexError> {
    let mut index = read_index_strict(store, dir, uid)?;
    // The move keeps the index it renamed, so its write takes a copy; this
    // runs only while legacy names are left.
    migrate_body_filenames(store, dir, &mut index, |index| write_index(dir, index.clone()))
        .map_err(IndexError::Io)?;
    Ok(index)
}

/// The position of the first entry whose id is `id`.
pub(crate) fn find_entry(entries: &[Entry], id: &JsString) -> Option<usize> {
    entries.iter().position(|entry| entry.id() == Some(id))
}
