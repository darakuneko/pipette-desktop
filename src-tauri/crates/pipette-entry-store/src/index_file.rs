// SPDX-License-Identifier: GPL-2.0-or-later
//! What is at the path of a store's index file, and how a file that is no
//! index is kept.
//!
//! The labels and clocks of a store's entries are only in its index, so a
//! write must never put a new index over one it could not use: a file that
//! cannot be read is an error, and a file that is no index of the store is
//! first renamed to `<name>.corrupt-<epoch ms>` beside it. A copy may name
//! the body files not changed after it was set aside, so a sweep of unnamed
//! bodies keeps those. A copy, of an index or of a body, expires after
//! [`TOMBSTONE_TTL_MS`]; the next sweep of its folder removes it, but not in
//! the run that made it.
//!
//! The time in a copy's name is the later of the clock's and the newest
//! change in the folder (and in its `packs/`): a clock that was wrong then
//! does not put the copy before the bodies it may name.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use pipette_js_json::{Object, Value};

use crate::merge::TOMBSTONE_TTL_MS;

/// Between a file's name and the time in the name of a copy of it.
const COPY_MARK: &str = ".corrupt-";

/// The paths handed out for copies by this process. None of them expires
/// while it runs: one made while the clock was lost carries a time long past.
static MADE_HERE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn made_here() -> std::sync::MutexGuard<'static, BTreeSet<PathBuf>> {
    MADE_HERE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The name of the index file of the entry stores.
pub const INDEX_FILE_NAME: &str = "index.json";

/// What is at an index file's path.
#[derive(Debug)]
pub enum IndexFile {
    Missing,
    /// Read, but not an index of the store: not JSON, not an object, or
    /// refused by the store (no entries list, the index of another store).
    Invalid,
    Index(Object),
}

/// Why an index file could not be told apart. Both leave it in place.
#[derive(Debug, thiserror::Error)]
pub enum IndexFileError {
    /// There, but it cannot be read.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// Nested deeper than pipette-js-json reads. `JSON.parse` reads it, so
    /// it is not replaced by what could be read of it.
    #[error("nested too deeply to read")]
    TooDeep,
}

/// Reads the index file at `path`, an index being a JSON object `is_index`
/// accepts. Invalid UTF-8 reads as U+FFFD, as `readFile(…, 'utf-8')` does.
pub fn read_index_file(
    path: &Path,
    is_index: impl FnOnce(&Object) -> bool,
) -> Result<IndexFile, IndexFileError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(IndexFile::Missing),
        Err(err) => {
            log::warn!("cannot read {}: {err}", path.display());
            return Err(err.into());
        }
    };
    match pipette_js_json::parse(&String::from_utf8_lossy(&bytes)) {
        Ok(Value::Object(root)) if is_index(&root) => Ok(IndexFile::Index(root)),
        Err(err) if err.is_nesting_too_deep() => Err(IndexFileError::TooDeep),
        _ => Ok(IndexFile::Invalid),
    }
}

/// A free path beside `path` for a copy of what it holds.
pub fn aside_path(path: &Path) -> PathBuf {
    aside_path_at(path, now_ms())
}

/// [`aside_path`] with `now_ms` as the clock's time.
fn aside_path_at(path: &Path, now_ms: u128) -> PathBuf {
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let mut epoch_ms = path.parent().map_or(now_ms, |dir| now_ms.max(newest_change(dir)));
    loop {
        let aside = path.with_file_name(format!("{name}{COPY_MARK}{epoch_ms}"));
        // A rename would replace a copy taken in the same millisecond.
        if fs::symlink_metadata(&aside).is_err() {
            made_here().insert(aside.clone());
            return aside;
        }
        epoch_ms += 1;
    }
}

/// The time of `path`'s last change in ms; `None` when it cannot be told.
fn changed_ms(path: &Path) -> Option<u128> {
    let changed = fs::metadata(path).and_then(|meta| meta.modified()).ok()?;
    changed.duration_since(UNIX_EPOCH).ok().map(|time| time.as_millis())
}

/// The newest change of a file in `dir` or in its `packs/`, where the pack
/// stores keep their bodies; 0 without one.
fn newest_change(dir: &Path) -> u128 {
    [dir.to_owned(), dir.join("packs")]
        .iter()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flat_map(|listing| listing.flatten())
        .filter(|item| item.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|item| changed_ms(&item.path()))
        .max()
        .unwrap_or(0)
}

/// Renames the file at `path` to [`aside_path`].
fn set_aside(path: &Path) -> io::Result<()> {
    let aside = aside_path(path);
    fs::rename(path, &aside)?;
    log::warn!("{} is not usable; moved it to {}", path.display(), aside.display());
    Ok(())
}

/// Every write of an index calls this first: a file at `path` that is no
/// index is set aside. Fails, so that nothing is written over it, when the
/// file cannot be read or renamed.
pub fn set_aside_invalid_index(path: &Path, is_index: impl FnOnce(&Object) -> bool) -> io::Result<()> {
    match read_index_file(path, is_index) {
        Ok(IndexFile::Invalid) => set_aside(path),
        Ok(IndexFile::Missing | IndexFile::Index(_)) => Ok(()),
        Err(IndexFileError::Io(err)) => Err(err),
        Err(err @ IndexFileError::TooDeep) => Err(io::Error::other(format!("{}: {err}", path.display()))),
    }
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// Keeps the file at `path` beside itself when it holds other bytes than
/// `incoming`, which is about to replace it: copied, or, when it cannot be
/// read, renamed, which needs no read. Fails, so that it is not replaced,
/// when neither works.
pub fn keep_differing_body(path: &Path, incoming: &[u8]) -> io::Result<()> {
    match fs::read(path) {
        Ok(current) if current != incoming => fs::write(aside_path(path), current),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => set_aside(path),
    }
}

/// The name a copy was taken of and the time it was taken at.
fn copy_of(name: &str) -> Option<(&str, u128)> {
    let (of, at) = name.rsplit_once(COPY_MARK)?;
    Some((of, at.parse().ok()?))
}

/// Whether `dir` holds a set-aside copy of its index, or cannot be listed to
/// tell.
pub fn has_set_aside_index(dir: &Path) -> bool {
    match fs::read_dir(dir) {
        Ok(listing) => listing.flatten().any(|item| {
            copy_of(&item.file_name().to_string_lossy()).is_some_and(|(of, _)| of == INDEX_FILE_NAME)
        }),
        Err(err) => err.kind() != io::ErrorKind::NotFound,
    }
}

/// The index copies of a folder, as a sweep of its bodies sees them.
#[derive(Clone, Copy, Debug)]
pub struct IndexCopies {
    /// When the newest was set aside; `None` without one.
    newest_ms: Option<u128>,
}

impl IndexCopies {
    /// Whether one may name the body at `path`: it was not changed after the
    /// newest was set aside.
    pub fn may_name(self, path: &Path) -> bool {
        let Some(newest) = self.newest_ms else { return false };
        changed_ms(path).is_none_or(|changed| changed <= newest)
    }
}

/// What a sweep of `dir` does first: removes the copies that have expired
/// and answers the index copies left. A folder that cannot be listed counts
/// as holding one that may name every body.
pub fn expire_copies(dir: &Path) -> IndexCopies {
    let listing = match fs::read_dir(dir) {
        Ok(listing) => listing,
        Err(err) => {
            let newest_ms = (err.kind() != io::ErrorKind::NotFound).then_some(u128::MAX);
            return IndexCopies { newest_ms };
        }
    };
    let ttl = u128::from(TOMBSTONE_TTL_MS.unsigned_abs());
    let now = now_ms();
    let mut newest_ms = None;
    for item in listing.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        let Some((of, at)) = copy_of(&name) else { continue };
        let expired = now.saturating_sub(at) >= ttl && !made_here().contains(&item.path());
        if expired && fs::remove_file(item.path()).is_ok() {
            continue;
        }
        if of == INDEX_FILE_NAME {
            newest_ms = newest_ms.max(Some(at));
        }
    }
    IndexCopies { newest_ms }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2020-01-01, where a clock that lost its time may start.
    const LOST: u128 = 1_577_836_800_000;

    #[test]
    fn a_copy_made_under_a_lost_clock_outlives_the_run_that_made_it() {
        let tmp = tempfile::tempdir().unwrap();
        let index = tmp.path().join(INDEX_FILE_NAME);
        fs::write(&index, "junk").unwrap();
        let then = UNIX_EPOCH + std::time::Duration::from_secs(1_577_836_000);
        fs::File::options().write(true).open(&index).unwrap().set_modified(then).unwrap();
        let aside = aside_path_at(&index, LOST);
        fs::rename(&index, &aside).unwrap();
        // The clock is right again by the time of the sweep.
        expire_copies(tmp.path());
        assert!(aside.exists());
    }
}
