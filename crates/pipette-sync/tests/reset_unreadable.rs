// SPDX-License-Identifier: GPL-2.0-or-later
//! The resets with a keyboard names file that cannot be read: the names are
//! secondary, so everything else is removed and the reset succeeds.

#![allow(clippy::unwrap_used, clippy::panic)]
#![cfg(unix)]

mod preflight_harness;
mod reset_harness;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use pipette_sync::reset::targets::{KeyboardTargets, LocalResetTargets, SyncResetTargets};
use reset_harness::{World, write};

const META: &str = "sync/meta/keyboard-names.json";

/// A world whose names file cannot be read, with files of two keyboards, the
/// favorites and the key labels on Drive; `None` where the file can be read
/// all the same (run as root).
async fn world() -> Option<World> {
    let w = World::new(|root| {
        write(root, "sync/keyboards/uid1/pipette_settings.json", "{}");
        write(root, META, r#"{"type":"keyboard-meta","version":1,"entries":[]}"#);
        fs::set_permissions(root.join(META), fs::Permissions::from_mode(0o000)).unwrap();
    });
    for name in [
        "keyboards_uid1_settings.enc",
        "keyboards_uid2_settings.enc",
        "favorites_macro.enc",
        "key-labels.enc",
    ] {
        w.add(name).await;
    }
    fs::read(w.root.join(META)).is_err().then_some(w)
}

fn drive(w: &World) -> Vec<String> {
    let mut names: Vec<String> = w.names().into_iter().map(|(_, name)| name).collect();
    names.retain(|name| name.ends_with(".enc") && !name.starts_with("password"));
    names.sort();
    names
}

#[tokio::test]
async fn a_keyboard_reset_succeeds() {
    let Some(w) = world().await else { return };
    w.resets.reset_keyboard_data("uid1").await.unwrap();
    assert!(!w.exists("sync/keyboards/uid1"));
    assert_eq!(drive(&w), ["favorites_macro.enc", "key-labels.enc", "keyboards_uid2_settings.enc"]);
}

#[tokio::test]
async fn a_reset_of_drive_removes_every_target() {
    for keyboards in [KeyboardTargets::All, KeyboardTargets::Uids(vec!["uid1".into(), "uid2".into()])] {
        let Some(w) = world().await else { return };
        let targets = SyncResetTargets {
            keyboards,
            favorites: true,
            i18n_packs: false,
            theme_packs: false,
            key_labels: true,
            typing_test_texts: true,
        };
        w.resets.reset_sync_targets(&targets).await.unwrap();
        assert!(drive(&w).is_empty(), "{:?}", drive(&w));
    }
}

#[tokio::test]
async fn a_full_local_reset_removes_the_names_too() {
    let Some(w) = world().await else { return };
    let all = LocalResetTargets {
        keyboards: true,
        favorites: true,
        app_settings: true,
        i18n_packs: true,
        theme_packs: true,
    };
    w.resets.reset_local_targets(&all).await.unwrap();
    assert!(!w.exists("sync/meta"));
}
