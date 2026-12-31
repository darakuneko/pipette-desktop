// SPDX-License-Identifier: GPL-2.0-or-later
//! Full passes over a local index that cannot be used: one that is no
//! index is set aside and the entries Drive has come back, one that cannot
//! be read fails its unit, and neither is uploaded as an empty list.

#![allow(clippy::unwrap_used, clippy::panic)]

mod execute_harness;
mod preflight_harness;

use std::fs;

#[cfg(unix)]
use execute_harness::PASSWORD;
use execute_harness::{Options, World, favorite_bundle, favorite_index, seed_favorites};
#[cfg(unix)]
use pipette_drive::canonical::Listing;
#[cfg(unix)]
use pipette_keyboard_stores::keyboard_meta_name_if_missing;
use pipette_keyboard_stores::{FavoriteType, list_favorites, save_favorite};
use pipette_sync::bundle::collect_all_sync_units;
use pipette_sync::execute::SyncExecuteResult;
use pipette_sync::local_data::{collect_export_categories, import_local_data};
use pipette_sync::scope::SyncScope;

const T: &str = "2025-01-01T00:00:00.000Z";
const UNIT: &str = "favorites/tapDance";
const INDEX: &str = "sync/favorites/tapDance/index.json";

#[cfg(unix)]
fn partial(units: &[&str]) -> SyncExecuteResult {
    SyncExecuteResult::Partial(units.iter().map(|u| (*u).to_owned()).collect())
}

/// The names in `dir` of the userData that start with `prefix`.
fn names(world: &World, dir: &str, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(world.root.join(dir))
        .map(|list| list.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.retain(|name| name.starts_with(prefix));
    names.sort();
    names
}

/// The contents of the set-aside copies of `name` in `dir`.
fn set_aside(world: &World, dir: &str, name: &str) -> Vec<String> {
    names(world, dir, &format!("{name}.corrupt-"))
        .iter()
        .map(|copy| fs::read_to_string(world.root.join(dir).join(copy)).unwrap())
        .collect()
}

/// The ids of the entries of an index, the deleted ones marked with `-`.
fn ids(text: &str) -> Vec<String> {
    let index: serde_json::Value = serde_json::from_str(text).unwrap();
    let mut ids: Vec<String> = index["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let dead = if e.get("deletedAt").is_some() { "-" } else { "" };
            format!("{dead}{}", e["id"].as_str().unwrap())
        })
        .collect();
    ids.sort();
    ids
}

fn drive_ids(world: &World, unit: &str) -> Vec<String> {
    let bundle: serde_json::Value = serde_json::from_str(&world.drive_content(unit).unwrap()).unwrap();
    ids(&bundle["index"].to_string())
}

fn deletes(requests: &[String]) -> usize {
    requests.iter().filter(|r| r.starts_with("delete:")).count()
}

async fn damaged(content: &'static str) -> World {
    World::with(Options::default(), move |root| {
        seed_favorites(root, "tapDance", &["1", "local"], T);
        fs::write(root.join(INDEX), content).unwrap();
    })
    .await
}

#[tokio::test]
async fn a_pass_brings_the_entries_of_a_damaged_index_back_from_drive() {
    for direction in ["upload", "download"] {
        let world = damaged("not json").await;
        world.seed_unit(UNIT, &favorite_bundle("tapDance", &["1", "r1"], T)).await;
        let before = collect_all_sync_units::<String>(&world.ctx, Ok((String::new(), Vec::new())));
        world.requests();

        let result = match direction {
            "upload" => world.upload(SyncScope::Favorites).await,
            _ => world.download(SyncScope::All).await,
        };
        assert_eq!(result, SyncExecuteResult::Completed, "{direction}");

        assert_eq!(ids(&world.read(INDEX).unwrap()), ["1", "r1"], "{direction}");
        assert_eq!(drive_ids(&world, UNIT), ["1", "r1"], "{direction}");
        assert_eq!(set_aside(&world, "sync/favorites/tapDance", "index.json"), ["not json"], "{direction}");
        assert_eq!(deletes(&world.requests()), 0, "{direction}");
        // A body only the set-aside index names stays, also once the index
        // is one a sweep trusts.
        world.seed_unit(UNIT, &favorite_bundle("tapDance", &["1", "r1", "r2"], T)).await;
        assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed, "{direction}");
        assert_eq!(ids(&world.read(INDEX).unwrap()), ["1", "r1", "r2"], "{direction}");
        assert!(world.read("sync/favorites/tapDance/tapDance_local.json").is_some(), "{direction}");

        let after = collect_all_sync_units::<String>(&world.ctx, Ok((String::new(), Vec::new())));
        assert_eq!(after, before, "{direction}: no new sync unit");
        let export = collect_export_categories(&world.ctx).unwrap();
        let export = pipette_js_json::stringify(&pipette_js_json::Value::Object(export));
        assert!(!export.contains("corrupt-") && export.contains("r2"), "{direction}: {export}");
    }
}

#[tokio::test]
async fn a_damaged_index_drive_has_nothing_for_is_not_uploaded() {
    for content in ["not json", r#"{"type":"tapDance"}"#, r#"{"type":"macro","entries":[]}"#] {
        let world = damaged(content).await;
        world.requests();
        assert_eq!(world.upload(SyncScope::Favorites).await, SyncExecuteResult::Completed);
        assert!(world.drive_content(UNIT).is_none(), "{content}");
        assert_eq!(world.read(INDEX).as_deref(), Some(content));
        assert_eq!(deletes(&world.requests()), 0);
    }
}

#[tokio::test]
async fn an_index_of_another_type_is_set_aside_by_the_merge() {
    let foreign = r#"{"type":"macro","entries":[{"id":"m","filename":"m_m.json","savedAt":"x"}]}"#;
    let world = damaged(foreign).await;
    world.seed_unit(UNIT, &favorite_bundle("tapDance", &["r1"], T)).await;
    assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
    assert_eq!(ids(&world.read(INDEX).unwrap()), ["r1"]);
    assert_eq!(drive_ids(&world, UNIT), ["r1"]);
    assert_eq!(set_aside(&world, "sync/favorites/tapDance", "index.json"), [foreign]);
}

#[tokio::test]
async fn a_newer_local_body_is_kept_when_drive_brings_an_older_one_back() {
    let world = World::with(Options::default(), |root| {
        seed_favorites(root, "tapDance", &["1"], T);
        fs::write(root.join(INDEX), "not json").unwrap();
        fs::write(root.join("sync/favorites/tapDance/tapDance_1.json"), "newer").unwrap();
    })
    .await;
    world.seed_unit(UNIT, &favorite_bundle("tapDance", &["1"], T)).await;
    assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
    assert_eq!(set_aside(&world, "sync/favorites/tapDance", "tapDance_1.json"), ["newer"]);
}

#[cfg(unix)]
#[tokio::test]
async fn a_pass_fails_a_unit_whose_index_cannot_be_read_and_changes_nothing() {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    let world = World::with(Options::default(), |root| seed_favorites(root, "tapDance", &["1"], T)).await;
    world.seed_unit(UNIT, &favorite_bundle("tapDance", &["r1"], T)).await;
    let index = world.root.join(INDEX);
    let before = fs::read(&index).unwrap();
    let remote = world.drive_content(UNIT).unwrap();
    let files = names(&world, "sync/favorites/tapDance", "");
    fs::set_permissions(&index, Permissions::from_mode(0o000)).unwrap();
    if fs::read(&index).is_ok() {
        return;
    }
    world.requests();

    let downloaded = world.download(SyncScope::All).await;
    let uploaded = world.upload(SyncScope::Favorites).await;

    fs::set_permissions(&index, Permissions::from_mode(0o644)).unwrap();
    assert_eq!(downloaded, partial(&[UNIT]));
    assert_eq!(uploaded, partial(&[UNIT]));
    assert_eq!(fs::read(&index).unwrap(), before);
    assert_eq!(names(&world, "sync/favorites/tapDance", ""), files);
    assert_eq!(world.drive_content(UNIT).unwrap(), remote);
    assert_eq!(deletes(&world.requests()), 0);
}

// --- The keyboard names and the pack roster ---

const META: &str = "meta/keyboard-names";
const META_PATH: &str = "sync/meta/keyboard-names.json";

fn meta_bundle() -> String {
    serde_json::json!({
        "type": "keyboard-meta", "key": "keyboard-names",
        "index": { "type": "keyboard-meta", "version": 1,
            "entries": [{ "uid": "0xA", "deviceName": "A", "updatedAt": T }] },
        "files": {},
    })
    .to_string()
}

#[tokio::test]
async fn damaged_keyboard_names_are_never_uploaded_as_none() {
    let world = World::with(Options::default(), |root| {
        fs::create_dir_all(root.join("sync/meta")).unwrap();
        fs::write(root.join(META_PATH), "not json").unwrap();
    })
    .await;
    assert_eq!(world.upload(SyncScope::All).await, SyncExecuteResult::Completed);
    assert!(world.drive_content(META).is_none());
    assert_eq!(world.read(META_PATH).as_deref(), Some("not json"));

    world.seed_unit(META, &meta_bundle()).await;
    assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
    assert!(world.read(META_PATH).unwrap().contains("0xA"));
    assert!(world.drive_content(META).unwrap().contains("0xA"));
    assert_eq!(set_aside(&world, "sync/meta", "keyboard-names.json"), ["not json"]);
}

#[tokio::test]
async fn a_damaged_roster_comes_back_from_drive_and_keeps_its_bodies() {
    let world = World::with(Options::default(), |root| {
        fs::create_dir_all(root.join("sync/themes/packs")).unwrap();
        fs::write(root.join("sync/themes/index.json"), "not json").unwrap();
        fs::write(root.join("sync/themes/packs/local-only.json"), "{}").unwrap();
    })
    .await;
    let roster = serde_json::json!({
        "type": "theme-index", "key": "theme-index",
        "index": { "metas": [{ "id": "r1", "name": "R", "version": "1", "savedAt": T,
            "filename": "packs/r1.json" }] },
        "files": {},
    })
    .to_string();
    world.seed_unit("themes/index", &roster).await;
    assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
    assert!(world.read("sync/themes/index.json").unwrap().contains("\"r1\""));
    assert_eq!(set_aside(&world, "sync/themes", "index.json"), ["not json"]);
    assert!(world.read("sync/themes/packs/local-only.json").is_some());
}

// --- Owners and bodies ---

#[tokio::test]
async fn an_index_without_an_owner_keeps_its_tombstones() {
    let world = World::with(Options::default(), |root| {
        fs::create_dir_all(root.join("sync/favorites/tapDance")).unwrap();
        let mut index: serde_json::Value =
            serde_json::from_str(&favorite_index("tapDance", &["1"], T)).unwrap();
        index["entries"][0]["deletedAt"] = "2026-10-15T00:00:00.000Z".into();
        index.as_object_mut().unwrap().remove("type");
        fs::write(root.join(INDEX), index.to_string()).unwrap();
    })
    .await;
    world.seed_unit(UNIT, &favorite_bundle("tapDance", &["1"], T)).await;
    assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
    assert_eq!(ids(&world.read(INDEX).unwrap()), ["-1"]);
    assert_eq!(drive_ids(&world, UNIT), ["-1"]);
    assert!(set_aside(&world, "sync/favorites/tapDance", "index.json").is_empty());
}

#[tokio::test]
async fn an_index_a_merge_creates_names_its_owner() {
    let world = World::new().await;
    let mut bundle: serde_json::Value =
        serde_json::from_str(&favorite_bundle("tapDance", &["r1"], T)).unwrap();
    bundle["index"].as_object_mut().unwrap().remove("type");
    world.seed_unit(UNIT, &bundle.to_string()).await;
    assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
    assert!(world.read(INDEX).unwrap().contains("\"type\": \"tapDance\""));
}

/// A damaged index over two entries, the second body newer than Drive's.
async fn damaged_with_a_newer_body() -> World {
    World::with(Options::default(), |root| {
        seed_favorites(root, "tapDance", &["1", "2"], T);
        fs::write(root.join(INDEX), "not json").unwrap();
        fs::write(root.join("sync/favorites/tapDance/tapDance_2.json"), "NEWER").unwrap();
    })
    .await
}

#[tokio::test]
async fn a_later_merge_keeps_a_body_no_local_entry_names() {
    let world = damaged_with_a_newer_body().await;
    world.seed_unit(UNIT, &favorite_bundle("tapDance", &["1"], T)).await;
    assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
    world.seed_unit(UNIT, &favorite_bundle("tapDance", &["1", "2"], T)).await;
    assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
    assert_eq!(set_aside(&world, "sync/favorites/tapDance", "tapDance_2.json"), ["NEWER"]);
}

#[tokio::test]
async fn a_merge_after_a_save_keeps_a_body_no_local_entry_names() {
    let world = damaged_with_a_newer_body().await;
    world.seed_unit(UNIT, &favorite_bundle("tapDance", &["1", "2"], T)).await;
    save_favorite(&world.ctx, FavoriteType::TapDance, "{}", "fresh").unwrap();
    assert_eq!(world.upload(SyncScope::Favorites).await, SyncExecuteResult::Completed);
    assert_eq!(set_aside(&world, "sync/favorites/tapDance", "tapDance_2.json"), ["NEWER"]);
}

fn theme_roster() -> String {
    serde_json::json!({
        "type": "theme-index", "key": "theme-index",
        "index": { "metas": [{ "id": "t1", "name": "T", "version": "1", "savedAt": T, "updatedAt": T,
            "filename": "packs/t1.json", "enabled": true,
            "clocks": { "created": T, "body": T, "name": T, "hub": T } }] },
        "files": {},
    })
    .to_string()
}

#[tokio::test]
async fn a_pack_body_drive_brings_back_keeps_the_local_one_aside() {
    // Over the damaged roster, and after a save made a new one of it.
    for roster in ["", r#"{"metas":[]}"#] {
        let world = World::with(Options::default(), move |root| {
            fs::create_dir_all(root.join("sync/themes/packs")).unwrap();
            fs::write(root.join("sync/themes/index.json"), roster).unwrap();
            if !roster.is_empty() {
                fs::write(root.join("sync/themes/index.json.corrupt-1798000000000"), "").unwrap();
            }
            fs::write(root.join("sync/themes/packs/t1.json"), "EDITED").unwrap();
        })
        .await;
        world.seed_unit("themes/index", &theme_roster()).await;
        let body = serde_json::json!({
            "type": "theme-pack", "key": "t1", "index": { "metas": [] }, "files": { "t1.json": "OLD" },
            "body": { "clock": T, "fields": { "version": "1" } },
        });
        world.seed_unit("themes/packs/t1", &body.to_string()).await;
        assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
        assert_eq!(world.read("sync/themes/packs/t1.json").as_deref(), Some("OLD"), "{roster}");
        assert_eq!(set_aside(&world, "sync/themes/packs", "t1.json"), ["EDITED"], "{roster}");
    }
}

// --- What cannot be read at that moment ---

#[cfg(unix)]
#[tokio::test]
async fn a_body_that_cannot_be_read_does_not_stop_its_unit() {
    let world = damaged("not json").await;
    let body = "sync/favorites/tapDance/tapDance_1.json";
    if !lock(&world, body) {
        return;
    }
    world.seed_unit(UNIT, &favorite_bundle("tapDance", &["1", "r1"], T)).await;
    assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
    assert_eq!(ids(&world.read(INDEX).unwrap()), ["1", "r1"]);
    assert_eq!(world.read(body).as_deref(), Some("{\"id\":\"1\"}"));
    assert_eq!(names(&world, "sync/favorites/tapDance", "tapDance_1.json.corrupt-").len(), 1);
}

#[cfg(unix)]
fn lock(world: &World, path: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(world.root.join(path), fs::Permissions::from_mode(0o000)).unwrap();
    fs::read(world.root.join(path)).is_err()
}

#[cfg(unix)]
#[tokio::test]
async fn a_unit_that_cannot_be_read_fails_instead_of_having_nothing_to_send() {
    for (unit, path) in [(UNIT, INDEX), (META, META_PATH), ("themes/index", "sync/themes/index.json")] {
        let world = World::new().await;
        match unit {
            UNIT => drop(save_favorite(&world.ctx, FavoriteType::TapDance, "{}", "n").unwrap()),
            META => keyboard_meta_name_if_missing(&world.ctx, Some("0xA"), Some("A")).unwrap(),
            _ => world.write(path, r#"{"metas":[{"id":"t1","name":"T","filename":"packs/t1.json"}]}"#),
        }
        if !lock(&world, path) {
            return;
        }
        // What a flush does with a pending unit: it settles one that succeeds.
        let listing = Listing::new(world.drive.inner.files().into_iter().map(|f| f.file).collect());
        assert!(world.units.sync_or_upload(unit, PASSWORD, &listing).await.is_err(), "{unit}");
        assert!(world.drive_content(unit).is_none(), "{unit}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn keyboard_names_that_cannot_be_read_do_not_fail_a_full_download() {
    let world = World::with(Options { store_backfill: true, ..Options::default() }, |root| {
        seed_favorites(root, "tapDance", &["1"], T);
        execute_harness::write(root, META_PATH, "{}");
    })
    .await;
    world.seed_unit(UNIT, &favorite_bundle("tapDance", &["1", "r1"], T)).await;
    if !lock(&world, META_PATH) {
        return;
    }
    assert_eq!(world.download(SyncScope::All).await, SyncExecuteResult::Completed);
    assert_eq!(ids(&world.read(INDEX).unwrap()), ["1", "r1"]);
}

// --- The Local Data import ---

#[tokio::test]
async fn an_import_over_a_file_that_is_no_index_keeps_a_copy() {
    let foreign = r#"{"type":"macro","entries":[{"id":"m","filename":"m_m.json","savedAt":"x"}]}"#;
    let shapes = [r#"{"type":"tapDance","entries":{}}"#, foreign, "{}", "[]", "null", "", "not json"];
    for content in shapes.into_iter().chain([r#"{"type":"macro"}"#, r#"{"entries":{}}"#]) {
        let world = damaged(content).await;
        fs::write(world.root.join("sync/favorites/tapDance/tapDance_1.json"), "NEWER").unwrap();
        let bundle: serde_json::Value =
            serde_json::from_str(&favorite_bundle("tapDance", &["1"], T)).unwrap();
        let file = serde_json::json!({
            "version": 1,
            "favorites": { "tapDance": { "index": bundle["index"], "files": bundle["files"] } },
        });
        let file = pipette_js_json::parse(&file.to_string()).unwrap();
        assert_eq!(import_local_data(&world.ctx, &file).unwrap(), [UNIT], "{content}");
        assert_eq!(set_aside(&world, "sync/favorites/tapDance", "index.json"), [content]);
        assert_eq!(set_aside(&world, "sync/favorites/tapDance", "tapDance_1.json"), ["NEWER"]);
        let listed = list_favorites(&world.ctx, FavoriteType::TapDance).unwrap();
        assert_eq!(listed.len(), 1, "{content}");
    }
}
