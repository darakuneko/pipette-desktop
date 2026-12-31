// SPDX-License-Identifier: GPL-2.0-or-later
//! A list of packs that cannot be used, while the app syncs: the app set up
//! as the program sets it up, on a Drive, a key store and a token endpoint
//! that are all in memory (the rig of the Settings window's tests).

#![allow(clippy::unwrap_used, clippy::expect_used)]

#[allow(dead_code)]
#[path = "settings_app/drive.rs"]
mod drive;
#[allow(dead_code)]
#[path = "app/os.rs"]
mod os;
#[allow(dead_code)]
#[path = "settings_app/rig.rs"]
mod rig;
#[allow(dead_code)]
#[path = "app/wire.rs"]
mod wire;

use std::path::Path;
use std::sync::Arc;

use gpui_kit::TestAppContext;
use pipette_js_json::Value;
use pipette_pack_stores::i18n as language_packs;
use pipette_sync::scope::SyncScope;
use pipette_sync_runtime::SyncDirection;
use pipette_ui::i18n::Translate as _;
use pipette_ui::state::app_state;

use rig::{Rig, start};

const PASSWORD: &str = "violet harbor cactus 41 drum";
const INDEX: &str = "sync/i18n/index.json";

fn translated(cx: &mut TestAppContext, key: &str) -> String {
    cx.update(|cx| cx.t(key).to_string())
}

fn chosen(cx: &mut TestAppContext) -> String {
    cx.update(|cx| app_state(cx).config.read(cx).text("language").unwrap_or_default().to_owned())
}

/// Signed in, with the Japanese pack chosen and uploaded to Drive. Gives the
/// config value of the pack.
fn with_a_pack_on_drive(cx: &mut TestAppContext) -> (Rig, String) {
    let rig = start(cx, "");
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    let pack =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sample-packs/i18n/i18n-packs-Japanese.json");
    let input = language_packs::SavePackInput {
        pack: Some(pipette_js_json::parse(&std::fs::read_to_string(pack).unwrap()).unwrap()),
        ..Default::default()
    };
    let meta = language_packs::save_pack(&stores, input).unwrap();
    let value = format!("pack:{}", meta.id().unwrap().to_string_lossy());
    rig.open_sync_settings(cx);
    rig.sign_in(cx);
    rig.save_password(cx, PASSWORD);
    rig.wait_for(cx, "sync-password-set");
    cx.update(|cx| {
        let backend = app_state(cx).backend();
        let executor = Arc::clone(&backend.services.executor);
        backend.block_on(async move { executor.execute_sync(SyncDirection::Upload, &SyncScope::All).await })
    })
    .unwrap()
    .unwrap();
    assert!(rig.world.drive.names().iter().any(|name| name.contains("i18n")));
    rig.click(cx, "settings-close");
    cx.update(|cx| {
        let config = app_state(cx).config.clone();
        let value = Value::from(value.as_str());
        config.update(cx, |config, cx| config.set("language", value, cx));
    });
    rig.frame(cx);
    (rig, value)
}

/// The list is read again, and the language window opened and pulled.
fn pull(rig: &Rig, cx: &mut TestAppContext) {
    cx.update(|cx| {
        let appearance = app_state(cx).appearance.clone();
        appearance.update(cx, |appearance, cx| appearance.packs_changed(cx));
    });
    rig.frame(cx);
    assert!(rig.exists(cx, "list-error-language"));
    rig.with(cx, pipette_ui::screens::open_language_packs);
    rig.wait_for(cx, "language-packs-unreadable");
    rig.click(cx, "language-packs-pull-button");
}

#[gpui_kit::test]
fn a_pull_brings_a_damaged_list_back_and_the_language_stays(cx: &mut TestAppContext) {
    let (rig, value) = with_a_pack_on_drive(cx);
    let japanese = translated(cx, "app.keyboardTab");
    let index = rig.user_data().join(INDEX);
    std::fs::write(&index, "not json").unwrap();
    pull(&rig, cx);
    rig.wait(cx, "the list", |rig, cx| {
        !rig.exists(cx, "language-packs-unreadable") && !rig.exists(cx, "list-error-language")
    });
    rig.wait(cx, "the language", |_, cx| translated(cx, "app.keyboardTab") == japanese);
    assert_eq!(chosen(cx), value);
    assert!(std::fs::read_to_string(&index).unwrap().contains("Japanese"));
}

#[gpui_kit::test]
fn a_pull_over_an_unreadable_list_fails_and_changes_nothing(cx: &mut TestAppContext) {
    let (rig, value) = with_a_pack_on_drive(cx);
    let on_drive = rig.world.drive.names();
    let index = rig.user_data().join(INDEX);
    std::fs::remove_file(&index).unwrap();
    std::fs::create_dir(&index).unwrap();
    pull(&rig, cx);
    rig.wait_for(cx, "language-packs-error");
    let failed = translated(cx, "sync.pullError.partial");
    assert_eq!(rig.label(cx, "language-packs-error"), failed);
    assert!(rig.exists(cx, "language-packs-unreadable"));
    assert_eq!(chosen(cx), value);
    assert_eq!(rig.world.drive.names(), on_drive);
}
