// SPDX-License-Identifier: GPL-2.0-or-later
//! A pack index that cannot be read stops every write, one that is no
//! index is set aside before the first write, and the pack bodies it may
//! name stay.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use common::{Harness, id};
use pipette_js_json::{Object, Value};
use pipette_pack_stores::i18n::{self, I18N_PACKS, SavePackInput};
use pipette_pack_stores::sync::run_pack_gc_after_pass;
use pipette_pack_stores::theme;

fn pack(name: &str) -> Value {
    let mut pack = Object::new();
    pack.insert("name", name.into());
    pack.insert("version", "0.1.0".into());
    Value::Object(pack)
}

fn save(h: &Harness, name: &str) -> Result<(), String> {
    let input = SavePackInput { pack: Some(pack(name)), ..SavePackInput::default() };
    i18n::save_pack(&h.ctx, input).map(drop).map_err(|err| err.to_string())
}

fn dir(h: &Harness) -> PathBuf {
    h.user_data().join("sync/i18n")
}

fn set_aside(h: &Harness) -> Vec<Vec<u8>> {
    let Ok(listing) = fs::read_dir(dir(h)) else { return Vec::new() };
    listing
        .flatten()
        .filter(|item| item.file_name().to_string_lossy().starts_with("index.json.corrupt-"))
        .map(|item| fs::read(item.path()).unwrap())
        .collect()
}

#[test]
fn a_save_over_a_file_that_is_no_index_sets_it_aside() {
    for content in ["not json", "[]", "null", r#"{"metas":{}}"#, r#"{"entries":[]}"#] {
        let h = Harness::new();
        h.write("sync/i18n/index.json", content);
        save(&h, "Alpha").unwrap();
        assert_eq!(set_aside(&h), [content.as_bytes()], "{content}");
    }
}

#[test]
fn lists_over_a_file_that_is_no_index_change_nothing() {
    let h = Harness::new();
    h.write("sync/i18n/index.json", "not json");
    h.write("sync/themes/index.json", "not json");
    let listed = i18n::list_metas(&h.ctx).unwrap();
    assert_eq!(listed.len(), 1, "the built-in English entry");
    assert!(theme::list_all_metas(&h.ctx).unwrap().is_empty());
    assert_eq!(fs::read_to_string(dir(&h).join("index.json")).unwrap(), "not json");
    assert!(set_aside(&h).is_empty());
    assert!(!dir(&h).join("packs").exists());
    assert!(h.notified.lock().unwrap().is_empty());
}

#[test]
fn a_change_that_finds_no_pack_leaves_the_file() {
    let h = Harness::new();
    h.write("sync/i18n/index.json", "not json");
    assert!(i18n::delete_pack(&h.ctx, &id(1).as_str().into()).is_err());
    assert_eq!(fs::read_to_string(dir(&h).join("index.json")).unwrap(), "not json");
    assert!(set_aside(&h).is_empty());
}

#[test]
fn the_cleanup_keeps_the_bodies_after_a_set_aside() {
    let h = Harness::new();
    save(&h, "Alpha").unwrap();
    let body = dir(&h).join("packs").join(format!("{}.json", id(1)));
    assert!(body.exists());
    h.write("sync/i18n/index.json", "not json");
    save(&h, "Beta").unwrap();
    run_pack_gc_after_pass(&h.ctx, &[I18N_PACKS.index_unit()], &[]);
    assert!(body.exists());
}

#[cfg(unix)]
#[test]
fn a_write_over_an_index_that_cannot_be_read_fails_and_writes_nothing() {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    let h = Harness::new();
    save(&h, "Alpha").unwrap();
    let index = dir(&h).join("index.json");
    let before = fs::read(&index).unwrap();
    let packs = || fs::read_dir(dir(&h).join("packs")).unwrap().count();
    let bodies = packs();
    fs::set_permissions(&index, Permissions::from_mode(0o000)).unwrap();
    if fs::read(&index).is_ok() {
        return;
    }
    let outcomes = [
        save(&h, "Beta"),
        i18n::delete_pack(&h.ctx, &id(1).as_str().into()).map_err(|err| err.to_string()),
        i18n::reorder_active(&h.ctx, &[]).map_err(|err| err.to_string()),
        i18n::rename_pack(&h.ctx, &id(1).as_str().into(), &"x".into())
            .map(drop)
            .map_err(|err| err.to_string()),
    ];
    let listed = i18n::list_metas(&h.ctx);
    let merged = I18N_PACKS.merge_synced_pack_index(&h.ctx, &[]);
    fs::set_permissions(&index, Permissions::from_mode(0o644)).unwrap();
    for outcome in outcomes {
        assert!(outcome.is_err(), "{outcome:?}");
    }
    assert_eq!(listed.unwrap().len(), 1, "the built-in English entry");
    assert!(!merged.applied);
    assert_eq!(fs::read(&index).unwrap(), before);
    assert_eq!(packs(), bodies);
}

#[test]
fn the_cleanup_sweeps_the_bodies_a_copy_cannot_name() {
    let h = Harness::new();
    save(&h, "Alpha").unwrap();
    h.write("sync/i18n/index.json", "not json");
    save(&h, "Beta").unwrap();
    let older = dir(&h).join("packs").join(format!("{}.json", id(1)));
    let younger = dir(&h).join("packs/younger.json");
    fs::write(&younger, "{}").unwrap();
    let later = SystemTime::now() + Duration::from_secs(60);
    fs::File::options().write(true).open(&younger).unwrap().set_modified(later).unwrap();
    run_pack_gc_after_pass(&h.ctx, &[I18N_PACKS.index_unit()], &[]);
    assert!(older.exists());
    assert!(!younger.exists());
}
