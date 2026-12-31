// SPDX-License-Identifier: GPL-2.0-or-later
//! The set-aside copies of an index: the bodies one may name stay, the
//! younger ones are swept, and a copy expires with the tombstones' TTL.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pipette_entry_store::{
    Entry, EntryStore, TOMBSTONE_TTL_MS, aside_path, migrate_body_filenames, set_aside_invalid_index,
    unlink_unreferenced_body_files,
};
#[cfg(unix)]
use pipette_entry_store::{has_set_aside_index, keep_differing_body};
use pipette_js_json::Value;

const HOUR: Duration = Duration::from_secs(3600);

fn now_ms() -> u64 {
    u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap()
}

/// Writes `name` in `dir`, last changed at `at`.
fn file(dir: &Path, name: &str, at: SystemTime) {
    fs::write(dir.join(name), name).unwrap();
    fs::File::options().write(true).open(dir.join(name)).unwrap().set_modified(at).unwrap();
}

fn sweep(dir: &Path) {
    unlink_unreferenced_body_files(EntryStore::Favorites, dir, &HashSet::new());
}

/// A copy set aside an hour ago, a body older and one younger than it.
fn folder() -> (tempfile::TempDir, String) {
    let tmp = tempfile::tempdir().unwrap();
    let copy = format!("index.json.corrupt-{}", now_ms() - 3_600_000);
    fs::write(tmp.path().join(&copy), "junk").unwrap();
    file(tmp.path(), "m_older.json", SystemTime::now() - 2 * HOUR);
    file(tmp.path(), "m_younger.json", SystemTime::now());
    (tmp, copy)
}

#[test]
fn a_body_a_copy_cannot_name_is_swept() {
    let (tmp, copy) = folder();
    sweep(tmp.path());
    assert!(tmp.path().join("m_older.json").exists());
    assert!(!tmp.path().join("m_younger.json").exists());
    assert!(tmp.path().join(copy).exists());
}

#[test]
fn an_expired_copy_goes_and_its_bodies_with_it() {
    let (tmp, young) = folder();
    let old = now_ms() - u64::try_from(TOMBSTONE_TTL_MS).unwrap() - 1000;
    let expired = [format!("index.json.corrupt-{old}"), format!("m_x.json.corrupt-{old}")];
    for name in &expired {
        fs::write(tmp.path().join(name), "junk").unwrap();
    }
    fs::remove_file(tmp.path().join(&young)).unwrap();
    sweep(tmp.path());
    for name in &expired {
        assert!(!tmp.path().join(name).exists(), "{name}");
    }
    assert!(!tmp.path().join("m_older.json").exists());
}

#[test]
fn the_legacy_cleanup_keeps_a_file_a_copy_may_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join(format!("index.json.corrupt-{}", now_ms() - 3_600_000)), "junk").unwrap();
    file(dir, "older.json", SystemTime::now() - 2 * HOUR);
    file(dir, "younger.json", SystemTime::now());
    let entry = |id: &str, filename: &str| {
        Entry::from_object([("id", Value::from(id)), ("filename", filename.into())].into_iter().collect())
    };
    let mut entries = vec![entry("a1", "older.json"), entry("b2", "younger.json")];
    migrate_body_filenames(EntryStore::Favorites, dir, &mut entries, |_| Ok(())).unwrap();
    assert!(dir.join("older.json").exists());
    assert!(!dir.join("younger.json").exists());
}

#[test]
fn two_copies_in_one_millisecond_both_stay() {
    let tmp = tempfile::tempdir().unwrap();
    let index = tmp.path().join("index.json");
    let now = now_ms();
    for at in now..now + 5000 {
        fs::write(tmp.path().join(format!("index.json.corrupt-{at}")), "taken").unwrap();
    }
    assert!(!aside_path(&index).exists());
    fs::write(&index, "junk").unwrap();
    set_aside_invalid_index(&index, |_| false).unwrap();
    let copies = fs::read_dir(tmp.path()).unwrap().count();
    assert_eq!(copies, 5001);
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_listed_counts_as_holding_a_copy() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("legacy.json"), "{}").unwrap();
    fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o300)).unwrap();
    // Root lists it anyway.
    if fs::read_dir(tmp.path()).is_ok() {
        return;
    }
    let held = has_set_aside_index(tmp.path());
    let entry = [("id", Value::from("a1")), ("filename", "legacy.json".into())];
    let mut entries = vec![Entry::from_object(entry.into_iter().collect())];
    migrate_body_filenames(EntryStore::Favorites, tmp.path(), &mut entries, |_| Ok(())).unwrap();
    fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(held);
    assert!(tmp.path().join("legacy.json").exists());
}

/// The times in the names of the index copies in `dir`.
fn stamps(dir: &Path) -> Vec<u64> {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|item| {
            let name = item.file_name().into_string().unwrap();
            name.strip_prefix("index.json.corrupt-")?.parse().ok()
        })
        .collect()
}

#[test]
fn a_copy_is_stamped_after_every_body_the_folder_holds() {
    for body in ["m_ahead.json", "packs/ahead.json"] {
        let tmp = tempfile::tempdir().unwrap();
        let index = tmp.path().join("index.json");
        fs::create_dir(tmp.path().join("packs")).unwrap();
        fs::write(&index, "junk").unwrap();
        // Written while the clock was ahead of where it is at the set-aside.
        file(tmp.path(), body, SystemTime::now() + 9 * HOUR);
        set_aside_invalid_index(&index, |_| false).unwrap();
        let ahead = now_ms() + 8 * 3_600_000;
        assert!(stamps(tmp.path())[0] > ahead, "{body}");
        sweep(tmp.path());
        assert!(tmp.path().join(body).exists(), "{body}");
    }
}

#[cfg(unix)]
#[test]
fn a_body_that_cannot_be_read_is_moved_aside() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let body = tmp.path().join("m_1.json");
    fs::write(&body, "local").unwrap();
    fs::set_permissions(&body, fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads it anyway.
    if fs::read(&body).is_ok() {
        return;
    }
    keep_differing_body(&body, b"remote").unwrap();
    assert!(!body.exists());
    let copies: Vec<_> = fs::read_dir(tmp.path()).unwrap().flatten().collect();
    assert_eq!(copies.len(), 1);
    assert!(copies[0].file_name().to_string_lossy().starts_with("m_1.json.corrupt-"));
}
