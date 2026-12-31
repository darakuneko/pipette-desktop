// SPDX-License-Identifier: GPL-2.0-or-later
//! An index file that is there but cannot be used is never lost: one that
//! cannot be read stops every write, and one that is no index of its store
//! is set aside before the first write. Reads change nothing.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::fs;
use std::path::PathBuf;

use common::{Harness, Node, recorded};
use pipette_js_json::{JsString, Value};
#[cfg(unix)]
use pipette_keyboard_stores::{
    FavoriteImport, delete_favorite, has_key_label_name, import_favorites, read_favorites_for_export,
    reorder_key_labels,
};
use pipette_keyboard_stores::{
    FavoriteType, KeyLabelSave, TypingTextSave, TypingTextStore, delete_key_label,
    keyboard_meta_name_if_missing, list_analyze_filters, list_favorites, list_key_labels, list_run_logs,
    list_snapshots, list_stored_keyboards, rename_favorite, rename_snapshot, save_analyze_filter,
    save_favorite, save_key_label, save_run_log, save_snapshot, tombstone_keyboard_meta,
};

const UID: &str = "kb-1";
const TD: FavoriteType = FavoriteType::TapDance;

/// One store: where its index is, a save of an entry named `n`, a change of
/// an entry that writes the index alone, and how many entries it lists.
struct Case {
    name: &'static str,
    index: &'static str,
    save: fn(&Harness, &str) -> Result<(), String>,
    change: fn(&Harness) -> Result<(), String>,
    list: fn(&Harness) -> usize,
}

fn text<T>(result: Result<T, impl ToString>) -> Result<(), String> {
    result.map(drop).map_err(|err| err.to_string())
}

fn key_label(name: &str) -> KeyLabelSave {
    KeyLabelSave {
        id: None,
        name: name.into(),
        uploader_name: None,
        map: Value::Object(std::iter::once(("KC_A", Value::from("a"))).collect()),
        composite_labels: None,
        keymap_applicable: false,
        hub_post_id: None,
        hub_updated_at: None,
        keep_current_name: false,
    }
}

fn run_log(run_id: &str) -> Value {
    pipette_js_json::parse(&format!(
        r#"{{"runId":"{run_id}","uid":"{UID}","startedAt":"2026-01-01T00:00:00.000Z","durationMs":5000,"mode":"words","language":"english","words":[{{"index":0,"display":"x","typed":"x","correct":true,"keystrokes":[{{"pressMs":0,"releaseMs":80,"keycode":1,"row":0,"col":0,"expectedChar":"x","correct":true}}]}}]}}"#
    ))
    .unwrap()
}

const CASES: &[Case] = &[
    Case {
        name: "snapshots",
        index: "sync/keyboards/kb-1/snapshots/index.json",
        save: |h, n| text(save_snapshot(&h.ctx, UID, "{}", "KB", n, None)),
        change: |h| text(rename_snapshot(&h.ctx, UID, &common::id(1), "renamed")),
        list: |h| list_snapshots(&h.ctx, UID).map_or(0, |l| l.len()),
    },
    Case {
        name: "analyze filters",
        index: "sync/keyboards/kb-1/analyze_filters/index.json",
        save: |h, n| text(save_analyze_filter(&h.ctx, UID, "{}", n, None)),
        change: |h| {
            text(pipette_keyboard_stores::rename_analyze_filter(&h.ctx, UID, &common::id(1), "renamed"))
        },
        list: |h| list_analyze_filters(&h.ctx, UID).map_or(0, |l| l.len()),
    },
    Case {
        name: "run logs",
        index: "sync/keyboards/kb-1/runs/index.json",
        save: |h, n| text(save_run_log(&h.ctx, UID, Some(&run_log(n)), true)),
        change: |h| text(save_run_log(&h.ctx, UID, Some(&run_log("first")), true)),
        list: |h| list_run_logs(&h.ctx, UID).map_or(0, |l| l.len()),
    },
    Case {
        name: "favorites",
        index: "sync/favorites/tapDance/index.json",
        save: |h, n| text(save_favorite(&h.ctx, TD, "{}", n)),
        change: |h| text(rename_favorite(&h.ctx, TD, &common::id(1), "renamed")),
        list: |h| list_favorites(&h.ctx, TD).map_or(0, |l| l.len()),
    },
    Case {
        name: "key labels",
        index: "sync/key-labels/index.json",
        save: |h, n| text(save_key_label(&h.ctx, &key_label(n))),
        change: |h| text(delete_key_label(&h.ctx, &common::id(1).as_str().into())),
        list: |h| list_key_labels(&h.ctx, false).map_or(0, |l| l.len()),
    },
    Case {
        name: "typing test texts",
        index: "sync/typing-test-texts/index.json",
        save: |h, n| text(TypingTextStore::default().save(&h.ctx, &TypingTextSave::new(n, "a b c"))),
        change: |h| text(TypingTextStore::default().delete(&h.ctx, &common::id(1).as_str().into())),
        list: |h| TypingTextStore::default().list(&h.ctx, false).map_or(0, |l| l.len()),
    },
    Case {
        name: "keyboard names",
        index: "sync/meta/keyboard-names.json",
        save: |h, n| text(keyboard_meta_name_if_missing(&h.ctx, Some(n), Some("KB"))),
        change: |h| text(tombstone_keyboard_meta(&h.ctx, "first")),
        list: |h| list_stored_keyboards(&h.ctx).map_or(0, |l| l.len()),
    },
];

fn path(h: &Harness, case: &Case) -> PathBuf {
    h.user_data().join(case.index)
}

/// The set-aside copies beside the index of `case`.
fn set_aside(h: &Harness, case: &Case) -> Vec<Vec<u8>> {
    let index = path(h, case);
    let prefix = format!("{}.corrupt-", index.file_name().unwrap().to_str().unwrap());
    let Ok(listing) = fs::read_dir(index.parent().unwrap()) else { return Vec::new() };
    listing
        .flatten()
        .filter(|item| item.file_name().to_string_lossy().starts_with(&prefix))
        .map(|item| fs::read(item.path()).unwrap())
        .collect()
}

/// The body files of `case`'s store.
fn bodies(h: &Harness, case: &Case) -> usize {
    let name = path(h, case);
    fs::read_dir(name.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|item| {
            let item = item.file_name().to_string_lossy().into_owned();
            !item.starts_with("index.json") && !item.starts_with("keyboard-names.json")
        })
        .count()
}

/// Files of no index: not JSON, not an object, no entries list, and an
/// index of another store.
const INVALID: &[&str] = &[
    r#"{"uid":"kb-1","entries":"#,
    "",
    "[1,2]",
    "null",
    r#"{"uid":"kb-1","type":"tapDance"}"#,
    r#"{"uid":"kb-1","type":"tapDance","entries":{}}"#,
];

#[test]
fn a_write_over_a_file_that_is_no_index_sets_it_aside() {
    for case in CASES {
        for content in INVALID {
            let h = Harness::new();
            let at = format!("{}: {content:?}", case.name);
            h.write(case.index, content);
            (case.save)(&h, "first").unwrap_or_else(|err| panic!("{at}: {err}"));
            assert_eq!(set_aside(&h, case), [content.as_bytes()], "{at}");
            assert_ne!(fs::read_to_string(path(&h, case)).unwrap(), *content, "{at}");
        }
    }
}

#[test]
fn reads_of_a_file_that_is_no_index_change_nothing() {
    for case in CASES {
        let h = Harness::new();
        h.write(case.index, "not json");
        fs::create_dir_all(h.user_data().join("sync/keyboards").join(UID)).unwrap();
        let before = recorded(h.user_data());
        (case.list)(&h);
        assert_eq!(recorded(h.user_data()), before, "{}", case.name);
        assert!(h.notified().is_empty(), "{}", case.name);
    }
}

#[test]
fn a_change_that_finds_no_entry_in_a_file_that_is_no_index_leaves_it() {
    for case in CASES.iter().filter(|c| !matches!(c.name, "run logs" | "keyboard names")) {
        let h = Harness::new();
        h.write(case.index, "not json");
        assert!((case.change)(&h).is_err(), "{}", case.name);
        assert_eq!(fs::read_to_string(path(&h, case)).unwrap(), "not json", "{}", case.name);
        assert!(set_aside(&h, case).is_empty(), "{}", case.name);
    }
}

#[test]
fn a_second_damage_keeps_the_first_copy() {
    for case in CASES {
        let h = Harness::new();
        h.write(case.index, "first damage");
        (case.save)(&h, "first").unwrap();
        h.write(case.index, "second damage");
        (case.save)(&h, "second").unwrap();
        let mut copies = set_aside(&h, case);
        copies.sort();
        assert_eq!(copies, [b"first damage".to_vec(), b"second damage".to_vec()], "{}", case.name);
    }
}

#[test]
fn bodies_no_entry_names_stay_after_a_set_aside() {
    // The run logs sweep the unnamed bodies on a save.
    let case = &CASES[2];
    let h = Harness::new();
    (case.save)(&h, "first").unwrap();
    (case.save)(&h, "second").unwrap();
    assert_eq!(bodies(&h, case), 2);
    h.write(case.index, "not json");
    h.clock.set(common::ms(common::T0) + 1_000);
    (case.save)(&h, "third").unwrap();
    (case.save)(&h, "fourth").unwrap();
    assert_eq!(bodies(&h, case), 4);
}

#[cfg(unix)]
mod unreadable {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// Takes the read permission from `path`; false where that does not stop
    /// a read (run as root).
    fn lock(path: &PathBuf) -> bool {
        fs::set_permissions(path, Permissions::from_mode(0o000)).unwrap();
        fs::read(path).is_err()
    }

    fn unlock(path: &PathBuf) {
        fs::set_permissions(path, Permissions::from_mode(0o644)).unwrap();
    }

    /// `write` over the unreadable index of a store with two entries fails
    /// and leaves every file as it was.
    fn refused(case: &Case, what: &str, write: impl Fn(&Harness) -> Result<(), String>) {
        let h = Harness::new();
        (case.save)(&h, "first").unwrap();
        (case.save)(&h, "second").unwrap();
        let before = recorded(h.user_data());
        let notified = h.notified();
        if !lock(&path(&h, case)) {
            return;
        }
        let result = write(&h);
        unlock(&path(&h, case));
        let at = format!("{} {what}", case.name);
        assert!(result.is_err(), "{at}: {result:?}");
        assert_eq!(recorded(h.user_data()), before, "{at}");
        assert_eq!(h.notified(), notified, "{at}");
    }

    #[test]
    fn a_write_over_an_index_that_cannot_be_read_fails_and_writes_nothing() {
        for case in CASES {
            refused(case, "save", |h| (case.save)(h, "third"));
            refused(case, "change", case.change);
        }
        refused(&CASES[3], "import", |h| {
            let favorite = FavoriteImport { label: "x".into(), saved_at: "y".into(), body: "{}".into() };
            text(import_favorites(&h.ctx, TD, &[favorite]))
        });
        refused(&CASES[3], "delete", |h| text(delete_favorite(&h.ctx, TD, &common::id(1))));
        refused(&CASES[4], "reorder", |h| text(reorder_key_labels(&h.ctx, &[JsString::from("x")])));
    }

    #[test]
    fn reads_of_an_index_that_cannot_be_read_change_nothing() {
        for case in CASES {
            let h = Harness::new();
            (case.save)(&h, "first").unwrap();
            let before = recorded(h.user_data());
            if !lock(&path(&h, case)) {
                return;
            }
            (case.list)(&h);
            let _ = has_key_label_name(&h.ctx, &"x".into(), None);
            let _ = read_favorites_for_export(&h.ctx, TD, None);
            unlock(&path(&h, case));
            assert_eq!(recorded(h.user_data()), before, "{}", case.name);
        }
    }
}

#[test]
fn a_missing_index_is_an_empty_list() {
    for case in CASES.iter().filter(|c| !matches!(c.name, "key labels")) {
        let h = Harness::new();
        assert_eq!((case.list)(&h), 0, "{}", case.name);
        assert!(!matches!(recorded(h.user_data()).get(case.index), Some(Node::File(_))), "{}", case.name);
    }
}

#[test]
fn the_built_in_label_is_listed_without_a_write_over_a_file_that_is_no_index() {
    let h = Harness::new();
    h.write("sync/key-labels/index.json", "not json");
    let listed = list_key_labels(&h.ctx, false).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id(), Some(&JsString::from("qwerty")));
    assert_eq!(fs::read_to_string(h.user_data().join("sync/key-labels/index.json")).unwrap(), "not json");
    assert!(!h.user_data().join("sync/key-labels/qwerty_builtin.json").exists());
}

#[test]
fn an_index_without_an_owner_is_the_folders() {
    let entry = |name: &str| {
        format!(r#"{{"id":"a","label":"A","filename":"{name}","savedAt":"2025-01-01T00:00:00.000Z"}}"#)
    };
    for case in &CASES[..4] {
        let h = Harness::new();
        h.write(case.index, &format!(r#"{{"entries":[{}]}}"#, entry("a_a.json")));
        let listed = (case.list)(&h);
        (case.save)(&h, "second").unwrap();
        assert_eq!((listed, (case.list)(&h)), (1, 2), "{}", case.name);
        assert!(set_aside(&h, case).is_empty(), "{}", case.name);
        let index = fs::read_to_string(path(&h, case)).unwrap();
        assert!(index.contains("\"uid\": \"kb-1\"") || index.contains("\"type\": \"tapDance\""), "{index}");
    }
}

#[test]
fn a_list_over_an_unusable_names_file_records_nothing() {
    let h = Harness::new();
    h.write("sync/meta/keyboard-names.json", "not json");
    h.write(
        "sync/keyboards/kb-1/snapshots/index.json",
        r#"{"uid":"kb-1","entries":[{"id":"a","filename":"KB_2026-02-01.pipette"}]}"#,
    );
    let before = recorded(h.user_data());
    assert_eq!(list_stored_keyboards(&h.ctx).unwrap().len(), 1);
    assert_eq!(recorded(h.user_data()), before);
}
