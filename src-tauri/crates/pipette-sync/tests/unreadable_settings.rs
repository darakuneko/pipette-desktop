// SPDX-License-Identifier: GPL-2.0-or-later
//! The sync and the Local Data import over a settings file that holds no
//! object, or cannot be read: neither is uploaded, the first is set aside
//! before Drive's replaces it, the second fails its unit.

#![allow(clippy::unwrap_used, clippy::panic)]

mod execute_harness;
mod preflight_harness;

use std::fs;

#[cfg(unix)]
use execute_harness::PASSWORD;
use execute_harness::{Options, World};
#[cfg(unix)]
use pipette_drive::canonical::Listing;
use pipette_sync::execute::SyncExecuteResult;
use pipette_sync::local_data::import_local_data;
use pipette_sync::scope::SyncScope;

const UNIT: &str = "keyboards/0xA/settings";
const DIR: &str = "sync/keyboards/0xA";
const FILE: &str = "sync/keyboards/0xA/pipette_settings.json";

fn bundle(settings: &str) -> String {
    serde_json::json!({
        "type": "settings", "key": "0xA", "index": { "uid": "0xA", "entries": [] },
        "files": { "pipette_settings.json": settings },
    })
    .to_string()
}

/// Settings of another computer, without a time, as older files are.
const REMOTE: &str = r#"{"_rev":1,"keyboardLayout":"german"}"#;

async fn world(content: &'static str) -> World {
    World::with(Options::default(), move |root| {
        fs::create_dir_all(root.join(DIR)).unwrap();
        fs::write(root.join(FILE), content).unwrap();
    })
    .await
}

fn copies(world: &World) -> Vec<String> {
    fs::read_dir(world.root.join(DIR))
        .unwrap()
        .flatten()
        .filter(|item| item.file_name().to_string_lossy().starts_with("pipette_settings.json.corrupt-"))
        .map(|item| fs::read_to_string(item.path()).unwrap())
        .collect()
}

#[tokio::test]
async fn a_pass_sets_a_damaged_file_aside_and_takes_what_drive_holds() {
    for content in ["not json", "[1]"] {
        let world = world(content).await;
        world.seed_unit(UNIT, &bundle(REMOTE)).await;
        assert_eq!(world.upload(SyncScope::All).await, SyncExecuteResult::Completed, "{content}");
        assert_eq!(world.read(FILE).as_deref(), Some(REMOTE), "{content}");
        assert_eq!(copies(&world), [content], "{content}");
        assert_eq!(world.drive_content(UNIT).as_deref(), Some(bundle(REMOTE).as_str()), "{content}");
    }
}

#[tokio::test]
async fn a_damaged_file_drive_has_nothing_for_is_not_uploaded() {
    let world = world("not json").await;
    assert_eq!(world.upload(SyncScope::All).await, SyncExecuteResult::Completed);
    assert!(world.drive_content(UNIT).is_none());
    assert_eq!(world.read(FILE).as_deref(), Some("not json"));
    assert!(copies(&world).is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn a_file_that_cannot_be_read_fails_its_unit_and_stays() {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    for on_drive in [true, false] {
        let world = world(r#"{"keyboardLayout":"dvorak"}"#).await;
        if on_drive {
            world.seed_unit(UNIT, &bundle(r#"{"_updatedAt":"2030-01-01T00:00:00.000Z"}"#)).await;
        }
        let remote = world.drive_content(UNIT);
        let path = world.root.join(FILE);
        fs::set_permissions(&path, Permissions::from_mode(0o000)).unwrap();
        if fs::read(&path).is_ok() {
            return;
        }
        let listing = Listing::new(world.drive.inner.files().into_iter().map(|f| f.file).collect());
        let result = world.units.sync_or_upload(UNIT, PASSWORD, &listing).await;
        fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();

        assert!(result.is_err(), "{on_drive}");
        assert_eq!(world.read(FILE).as_deref(), Some(r#"{"keyboardLayout":"dvorak"}"#), "{on_drive}");
        assert_eq!(world.drive_content(UNIT), remote, "{on_drive}");
    }
}

#[tokio::test]
async fn an_import_over_a_damaged_file_keeps_a_copy() {
    for content in ["not json", "[1]"] {
        let world = world(content).await;
        let file = serde_json::json!({
            "version": 1,
            "settings": { "0xA": { "files": { "pipette_settings.json":
                r#"{"_updatedAt":"2030-01-01T00:00:00.000Z"}"# } } },
        });
        let file = pipette_js_json::parse(&file.to_string()).unwrap();
        assert_eq!(import_local_data(&world.ctx, &file).unwrap(), [UNIT], "{content}");
        assert_eq!(copies(&world), [content], "{content}");
    }
}
