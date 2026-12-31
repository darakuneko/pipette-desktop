// SPDX-License-Identifier: GPL-2.0-or-later
//! The index file of the stores with error codes (the key labels and the
//! typing test texts), how it is read and written, and the name rules
//! they share.
//!
//! `index.json` is `{entries}` written as `JSON.stringify(index, null, 2)`.
//! A file that is not an object or has no `entries` list is no index: it
//! reads as empty, and the next write sets it aside first
//! (`pipette_entry_store::IndexFile`). A file that cannot be read also
//! reads as empty, and fails every write. One nested too deeply to parse
//! here (`JSON.parse` reads it) fails every operation. The writers read it
//! under the store's lock with the legacy body names moved to id-carrying
//! ones.

use std::fs;
use std::io;
use std::path::Path;

use pipette_entry_store::{
    Entry, EntryList, EntryStore, INDEX_FILE_NAME, IndexFile, IndexFileError, js_trim,
    migrate_body_filenames, normalize_entries, read_index_file, set_aside_invalid_index, utf16_len,
};
use pipette_js_json::{JsString, Object, Value};

use crate::coded_error::{CodedStoreError, ErrorCode};
use crate::entry_files::{body_path_of, name_key, read_text};

/// The longest name of a key label or a typing test text, in UTF-16 code
/// units.
pub const MAX_NAME_LENGTH: usize = 100;

/// How a store reads its index.
pub(crate) struct IndexSpec {
    pub store: EntryStore,
    /// Whether the index's other top-level fields are kept for a write that
    /// changes entries in place (the key labels'), rather than every write
    /// writing `{entries}` alone (the typing test texts').
    pub keeps_other_fields: bool,
    /// What the store does to each entry [`read_index`] reads.
    pub on_read: fn(&mut Entry),
}

/// The index file: its top-level object, whose `entries` holds the place of
/// [`Self::entries`] (the entries as v2 entries) for a write.
pub(crate) struct EntryIndex {
    root: Object,
    pub entries: Vec<Entry>,
}

impl EntryIndex {
    /// An index of `entries` alone, `{entries}`.
    pub fn bare(entries: Vec<Entry>) -> Self {
        Self { root: std::iter::once(("entries", Value::Array(Vec::new()))).collect(), entries }
    }
}

impl EntryList for EntryIndex {
    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn entries_mut(&mut self) -> &mut [Entry] {
        &mut self.entries
    }
}

fn is_index(root: &Object) -> bool {
    matches!(root.get("entries"), Some(Value::Array(_)))
}

/// What a reader may tell of the index in `dir`.
pub(crate) enum Listed {
    /// The index; empty when the file is missing.
    Index(EntryIndex),
    /// The file is there but cannot be read or is no index.
    Unusable,
}

/// The index in `dir`, empty when the file is missing and `None` when it is
/// no index. A file that cannot be read is an error.
fn read_index_strict<C: ErrorCode>(
    spec: &IndexSpec,
    dir: &Path,
) -> Result<Option<EntryIndex>, CodedStoreError<C>> {
    let path = dir.join(INDEX_FILE_NAME);
    let mut root = match read_index_file(&path, is_index) {
        Ok(IndexFile::Index(root)) => root,
        Ok(IndexFile::Missing) => return Ok(Some(EntryIndex::bare(Vec::new()))),
        Ok(IndexFile::Invalid) => return Ok(None),
        Err(IndexFileError::Io(err)) => return Err(err.into()),
        Err(IndexFileError::TooDeep) => return Err(CodedStoreError::TooDeep(path)),
    };
    let mut entries = normalize_entries(spec.store, root.get("entries"));
    entries.iter_mut().for_each(spec.on_read);
    if !spec.keeps_other_fields {
        return Ok(Some(EntryIndex::bare(entries)));
    }
    // Holds the place of the entries, which a write puts back.
    root.insert("entries", Value::Array(Vec::new()));
    Ok(Some(EntryIndex { root, entries }))
}

/// The index in `dir` for a reader that must tell an unusable file from an
/// empty list. Never write what this answers.
pub(crate) fn list_index<C: ErrorCode>(spec: &IndexSpec, dir: &Path) -> Result<Listed, CodedStoreError<C>> {
    match read_index_strict(spec, dir) {
        Ok(Some(index)) => Ok(Listed::Index(index)),
        Ok(None) | Err(CodedStoreError::Io(_)) => Ok(Listed::Unusable),
        Err(err) => Err(err),
    }
}

/// The index in `dir` for a reader: empty when the file is missing or
/// unusable. Never write what this answers.
pub(crate) fn read_index<C: ErrorCode>(
    spec: &IndexSpec,
    dir: &Path,
) -> Result<EntryIndex, CodedStoreError<C>> {
    Ok(match list_index(spec, dir)? {
        Listed::Index(index) => index,
        Listed::Unusable => EntryIndex::bare(Vec::new()),
    })
}

pub(crate) fn write_index(dir: &Path, index: &EntryIndex) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(INDEX_FILE_NAME);
    set_aside_invalid_index(&path, is_index)?;
    let mut root = index.root.clone();
    root.insert("entries", Value::Array(index.entries.iter().cloned().map(Value::from).collect()));
    let text = pipette_js_json::stringify_with_gap(&Value::Object(root), "  ");
    pipette_fs::write_file_atomic(&path, text.as_bytes())
}

/// The index for a writer holding the store's lock, with the legacy body
/// names moved to id-carrying ones (written back when any moved). A file
/// that cannot be read is an error; one that is no index reads as empty and
/// is set aside by the write.
pub(crate) fn read_index_locked<C: ErrorCode>(
    spec: &IndexSpec,
    dir: &Path,
) -> Result<EntryIndex, CodedStoreError<C>> {
    let mut index = read_index_strict(spec, dir)?.unwrap_or_else(|| EntryIndex::bare(Vec::new()));
    migrate_body_filenames(spec.store, dir, &mut index, |index| write_index(dir, index))?;
    Ok(index)
}

pub(crate) fn has_id(entry: &Entry, id: &JsString) -> bool {
    entry.id() == Some(id)
}

/// The first live entry other than `exclude_id` whose name is `name`,
/// ignoring case and surrounding whitespace. Fails as JavaScript does on a
/// name that is not a string: `name` read as `name`, or a checked entry's.
pub(crate) fn find_active_by_name<'a, C: ErrorCode>(
    entries: &'a [Entry],
    name: &Value,
    exclude_id: Option<&JsString>,
) -> Result<Option<&'a Entry>, CodedStoreError<C>> {
    let target = name_key(Some(name), "name").map_err(CodedStoreError::Type)?;
    for entry in entries {
        if entry.is_deleted() || exclude_id.is_some_and(|id| has_id(entry, id)) {
            continue;
        }
        if name_key(entry.get("name"), "e.name").map_err(CodedStoreError::Type)? == target {
            return Ok(Some(entry));
        }
    }
    Ok(None)
}

/// `validateName`: the name trimmed, refused when empty or longer than
/// [`MAX_NAME_LENGTH`] code units.
pub(crate) fn validate_name<C: ErrorCode>(name: &JsString) -> Result<JsString, CodedStoreError<C>> {
    let name = js_trim(name);
    if name.is_empty() {
        return Err(CodedStoreError::invalid_name("name must not be empty"));
    }
    if utf16_len(&name) > MAX_NAME_LENGTH {
        return Err(CodedStoreError::invalid_name(&format!(
            "name must be at most {MAX_NAME_LENGTH} characters"
        )));
    }
    Ok(name)
}

/// The JSON of a body or an imported file, as `JSON.parse(readFile(…))`
/// reads it.
pub(crate) fn read_json<C: ErrorCode>(path: &Path) -> Result<Value, CodedStoreError<C>> {
    pipette_js_json::parse(&read_text(path)?).map_err(|err| {
        if err.is_nesting_too_deep() {
            CodedStoreError::TooDeep(path.to_path_buf())
        } else {
            CodedStoreError::Syntax(err.to_string())
        }
    })
}

/// Writes the body of an entry whose filename the store made, with
/// two-space indentation.
pub(crate) fn write_body<C: ErrorCode>(
    dir: &Path,
    filename: &JsString,
    body: &Object,
) -> Result<(), CodedStoreError<C>> {
    fs::create_dir_all(dir)?;
    let path = body_path_of(dir, &filename.to_string_lossy()).ok_or(CodedStoreError::InvalidFilename)?;
    let text = pipette_js_json::stringify_with_gap(&Value::Object(body.clone()), "  ");
    Ok(pipette_fs::write_file_atomic(&path, text.as_bytes())?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KeyLabelErrorCode;

    #[test]
    fn names_are_trimmed_and_at_most_100_code_units() {
        let validate = validate_name::<KeyLabelErrorCode>;
        assert_eq!(validate(&"  Alpha \u{3000}".into()).unwrap(), JsString::from("Alpha"));
        let empty = validate(&" \u{feff}\n".into()).unwrap_err();
        assert_eq!(empty.to_string(), "name must not be empty");
        let hundred = format!("{}😀", "b".repeat(98));
        assert_eq!(validate(&hundred.as_str().into()).unwrap(), JsString::from(hundred.as_str()));
        let long = validate(&format!("{}😀", "a".repeat(99)).into()).unwrap_err();
        assert_eq!(long.to_string(), "name must be at most 100 characters");
        assert_eq!(long.code(), "INVALID_NAME");
    }

    #[test]
    fn a_name_that_is_not_a_string_fails_the_lookup_with_its_type_error() {
        let entries = [Entry::from_object(
            [("id", Value::from("a")), ("name", Value::Number(5.0))].into_iter().collect(),
        )];
        let err = find_active_by_name::<KeyLabelErrorCode>(&entries, &Value::from("x"), None).unwrap_err();
        assert_eq!(err.to_string(), "TypeError: e.name.trim is not a function");
        let err = find_active_by_name::<KeyLabelErrorCode>(&[], &Value::Null, None).unwrap_err();
        assert_eq!(err.to_string(), "TypeError: Cannot read properties of null (reading 'trim')");
    }
}
