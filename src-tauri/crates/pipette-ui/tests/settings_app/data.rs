// SPDX-License-Identifier: GPL-2.0-or-later
//! The Data window: deletes on Google Drive that act on what was confirmed,
//! and that run to their end when the window closes.

use gpui_kit::TestAppContext;
use pipette_drive::fake::DriveOp;
use pipette_drive::trash_names::trash_file_name;
use pipette_drive::{DriveApi as _, DriveFile};
use pipette_ui::state::app_state;

use crate::rig::{Rig, start};

const PASSWORD: &str = "violet harbor cactus 41 drum";

/// Signed in, with two favorites' kinds on Drive.
fn with_data_on_drive(cx: &mut TestAppContext) -> Rig {
    let rig = start(cx, "");
    cx.update(|cx| {
        let stores = app_state(cx).backend().services.stores.clone();
        for (ty, json) in [
            (pipette_keyboard_stores::FavoriteType::Macro, r#"{"type":"macro","data":[[["text","a"]]]}"#),
            (pipette_keyboard_stores::FavoriteType::Combo, r#"{"type":"combo","data":{}}"#),
        ] {
            pipette_keyboard_stores::save_favorite(&stores, ty, json, "kept").unwrap();
        }
    });
    rig.open_sync_settings(cx);
    rig.sign_in(cx);
    rig.save_password(cx, PASSWORD);
    rig.wait_for(cx, "sync-password-set");
    rig.click_in(cx, "settings-panel", "sync-now");
    rig.wait(cx, "the upload", |rig, _| favorite_files(rig).len() == 2);
    rig.wait(cx, "the end of the sync", |rig, cx| {
        rig.exists(cx, "sync-status-label") && rig.label(cx, "sync-status-label") == "Synced"
    });
    rig.click(cx, "settings-close");
    rig
}

fn favorite_files(rig: &Rig) -> Vec<DriveFile> {
    let files = rig.world.drive.memory.files().into_iter().map(|stored| stored.file);
    files.filter(|file| file.name.starts_with("favorites_")).collect()
}

fn open_page(rig: &Rig, cx: &mut TestAppContext, group: &'static str, page: &'static str) {
    rig.click(cx, "data-button");
    rig.wait_for(cx, group);
    rig.click(cx, group);
    rig.wait_for(cx, page);
    rig.click(cx, page);
}

/// Renames the Drive file into the Trash, as a delete on another machine does.
fn trash(cx: &mut TestAppContext, rig: &Rig, file: &DriveFile) -> String {
    let name = trash_file_name(file, pipette_time::now_ms()).unwrap();
    let drive = std::sync::Arc::clone(&rig.world.drive);
    let id = file.id.clone();
    cx.update(|cx| {
        app_state(cx)
            .backend()
            .block_on(async move { drive.memory.rename(id, name).await })
            .unwrap()
            .unwrap();
    });
    file.id.clone()
}

#[gpui_kit::test]
fn a_reset_on_drive_ends_when_its_window_closes(cx: &mut TestAppContext) {
    let rig = with_data_on_drive(cx);
    open_page(&rig, cx, "nav-sync", "nav-sync-cloud-data");
    rig.wait_for(cx, "cloud-data-reset-favorites");
    rig.world.drive.hold(DriveOp::Delete);
    rig.click(cx, "cloud-data-reset-favorites");
    // Nothing is removed before the second press.
    assert_eq!(favorite_files(&rig).len(), 2);
    rig.click(cx, "cloud-data-confirm-favorites");
    rig.wait(cx, "the delete", |rig, _| rig.world.drive.is_waiting());
    rig.click(cx, "data-modal-close");
    assert!(!rig.exists(cx, "data-modal-close"));
    rig.world.drive.release();
    rig.wait(cx, "the deletes", |rig, _| favorite_files(rig).is_empty());
    // The next window opens where this one was, and shows what is left.
    rig.click(cx, "data-button");
    // The key labels the sync uploaded with the favorites are still there.
    rig.wait_for(cx, "cloud-data-reset-keyLabels");
    assert!(!rig.exists(cx, "cloud-data-reset-favorites"));
}

#[gpui_kit::test]
fn a_delete_from_the_trash_takes_only_the_confirmed_file(cx: &mut TestAppContext) {
    let rig = with_data_on_drive(cx);
    let files = favorite_files(&rig);
    let first = trash(cx, &rig, &files[0]);
    open_page(&rig, cx, "nav-sync", "nav-sync-trash");
    rig.wait(cx, "the Trash", |rig, cx| rig.exists(cx, row("trash-delete-", &first)));
    rig.click(cx, row("trash-delete-", &first));
    // Another file reaches the Trash between the two presses.
    let second = trash(cx, &rig, &files[1]);
    rig.click(cx, row("trash-delete-confirm-", &first));
    rig.wait(cx, "the delete", |rig, _| rig.world.drive.memory.files().iter().all(|f| f.file.id != first));
    assert!(rig.world.drive.memory.files().iter().any(|f| f.file.id == second));
}

#[gpui_kit::test]
fn a_file_restored_elsewhere_is_not_deleted(cx: &mut TestAppContext) {
    let rig = with_data_on_drive(cx);
    let file = favorite_files(&rig)[0].clone();
    let id = trash(cx, &rig, &file);
    open_page(&rig, cx, "nav-sync", "nav-sync-trash");
    rig.wait(cx, "the Trash", |rig, cx| rig.exists(cx, row("trash-delete-", &id)));
    rig.click(cx, row("trash-delete-", &id));
    // Another machine takes the file back out of the Trash.
    let drive = std::sync::Arc::clone(&rig.world.drive);
    let (back, name) = (id.clone(), file.name.clone());
    cx.update(|cx| {
        app_state(cx)
            .backend()
            .block_on(async move { drive.memory.rename(back, name).await })
            .unwrap()
            .unwrap();
    });
    rig.click(cx, row("trash-delete-confirm-", &id));
    rig.wait_for(cx, "trash-error");
    assert!(rig.world.drive.memory.files().iter().any(|f| f.file.id == id && f.file.name == file.name));
}

fn row(prefix: &str, id: &str) -> gpui_kit::ElementId {
    gpui_kit::SharedString::from(format!("{prefix}{id}")).into()
}
