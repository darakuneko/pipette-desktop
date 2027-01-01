// SPDX-License-Identifier: GPL-2.0-or-later
//! The Settings window: the config, the sign-in, the sync password and a
//! password change that is interrupted and taken up again.

use gpui_kit::TestAppContext;
use pipette_drive::fake::DriveOp;
use pipette_sync::codec::{EnvelopeCodec as _, EnvelopeCrypto};
use pipette_ui::state::{self, app_state};
use zeroize::Zeroizing;

use crate::rig::{Rig, World, start, start_in};

/// Invented passwords, strong enough to be taken.
const OLD: &str = "violet harbor cactus 41 drum";
const NEW: &str = "copper lantern orbit 93 moss";

/// Whether `password` opens every data file on Drive.
fn opens_data(cx: &mut TestAppContext, world: &World, password: &str) -> bool {
    let data: Vec<Vec<u8>> = world
        .drive
        .memory
        .files()
        .into_iter()
        .filter(|f| f.file.name.starts_with("favorites_"))
        .map(|f| f.content)
        .collect();
    assert!(!data.is_empty(), "no data files: {:?}", world.drive.names());
    data.into_iter().all(|content| {
        cx.update(|cx| {
            let password = Zeroizing::new(password.to_owned());
            app_state(cx).backend().block_on(EnvelopeCrypto.open(content, password)).unwrap().is_ok()
        })
    })
}

/// A saved macro, which a sync uploads.
fn save_favorite(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let stores = app_state(cx).backend().services.stores.clone();
        pipette_keyboard_stores::save_favorite(
            &stores,
            pipette_keyboard_stores::FavoriteType::Macro,
            r#"{"type":"macro","data":[[["text","hello"]]]}"#,
            "greeting",
        )
        .unwrap();
    });
}

/// Signed in, with a password and one favorite on Drive.
fn with_data_on_drive(cx: &mut TestAppContext, config: &str) -> Rig {
    let rig = start(cx, config);
    save_favorite(cx);
    rig.open_sync_settings(cx);
    rig.sign_in(cx);
    rig.save_password(cx, OLD);
    rig.wait_for(cx, "sync-password-set");
    rig.click_in(cx, "settings-panel", "sync-now");
    rig.wait(cx, "the upload", |rig, _| {
        rig.world.drive.names().iter().any(|name| name.starts_with("favorites_"))
    });
    rig.wait(cx, "the end of the sync", |rig, cx| {
        rig.exists(cx, "sync-status-label") && rig.label(cx, "sync-status-label") == "Synced"
    });
    rig
}

/// Opens the change form and sends the new password.
fn change_password(rig: &Rig, cx: &mut TestAppContext) {
    rig.click_in(cx, "settings-panel", "sync-password-change-btn");
    rig.save_password(cx, NEW);
}

#[gpui_kit::test]
fn a_setting_is_written_and_kept(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.click(cx, "settings-button");
    rig.wait_for(cx, "settings-tab-tools");
    let before = rig.config()["debugMode"].as_bool().unwrap_or(false);
    let row = gpui_kit::ElementId::from("settings-debug-mode-row");
    rig.click_in(cx, "settings-panel", gpui_kit::ElementId::from((row, "toggle")));
    rig.wait(cx, "the write", |rig, _| rig.config()["debugMode"].as_bool() == Some(!before));
    rig.click(cx, "settings-close");
    assert!(!rig.exists(cx, "settings-tab-tools"));
}

#[gpui_kit::test]
fn the_account_and_the_password_reach_the_services(cx: &mut TestAppContext) {
    let rig = with_data_on_drive(cx, "");
    assert_eq!(rig.stored_password(cx).as_deref(), Some(OLD));
    assert!(rig.world.drive.names().contains(&"password-check.enc".to_owned()));
    assert!(opens_data(cx, &rig.world, OLD));
    // Nothing of the password is in the app's files.
    let log = std::fs::read_to_string(rig.user_data().join("config.json")).unwrap_or_default();
    assert!(!log.contains(OLD));
}

#[gpui_kit::test]
fn a_change_stopped_by_a_lost_connection_is_taken_up_after_a_restart(cx: &mut TestAppContext) {
    let rig = with_data_on_drive(cx, "");
    // Lost once the change has its lock and starts to rewrite the files.
    rig.world.drive.lose_at(DriveOp::Update);
    change_password(&rig, cx);
    rig.wait_for(cx, "sync-password-change-panel");
    assert!(opens_data(cx, &rig.world, OLD));

    rig.world.drive.reconnect();
    let (dir, world) = (rig.copy_user_data(), rig.world.clone());
    drop(rig);
    cx.quit();
    let cx = &mut cx.new_app();
    let rig = start_in(cx, dir, world);
    rig.open_sync_settings(cx);
    rig.wait_for(cx, "sync-password-change-resume");
    rig.click_in(cx, "settings-panel", "sync-password-change-resume");
    rig.wait_for(cx, "sync-password-set");
    assert!(!rig.exists(cx, "sync-password-change-panel"));
    assert_eq!(rig.stored_password(cx).as_deref(), Some(NEW));
    assert!(opens_data(cx, &rig.world, NEW));
}

#[gpui_kit::test]
fn a_change_goes_on_when_its_window_closes(cx: &mut TestAppContext) {
    // With the tray the app stays when its window closes.
    let mut rig = with_data_on_drive(cx, r#"{"trayResident":true}"#);
    rig.world.drive.hold(DriveOp::Update);
    change_password(&rig, cx);
    rig.wait(cx, "the rewrite", |rig, _| rig.world.drive.is_waiting());
    // The window goes while the change runs.
    rig.close_window(cx);
    rig.world.drive.release();
    rig.wait(cx, "the new password", |rig, cx| rig.stored_password(cx).as_deref() == Some(NEW));
    rig.open_window(cx);
    rig.open_sync_settings(cx);
    rig.wait_for(cx, "sync-password-set");
    assert!(!rig.exists(cx, "sync-password-change-panel"));
    assert!(opens_data(cx, &rig.world, NEW));
}

#[gpui_kit::test]
fn a_change_stopped_by_a_quit_is_taken_up_after_a_restart(cx: &mut TestAppContext) {
    let rig = with_data_on_drive(cx, "");
    rig.world.drive.hold(DriveOp::Update);
    change_password(&rig, cx);
    rig.wait(cx, "the rewrite", |rig, _| rig.world.drive.is_waiting());
    // The services count as quitting once the quit is asked for, so the change
    // stops at its next step.
    cx.update(state::request_quit);
    rig.world.drive.release();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !cx.update(|cx| state::quit_finished(cx)) {
        assert!(std::time::Instant::now() < until, "the quit did not end");
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    let (dir, world) = (rig.copy_user_data(), rig.world.clone());
    drop(rig);
    cx.quit();
    let cx = &mut cx.new_app();
    let rig = start_in(cx, dir, world);
    rig.open_sync_settings(cx);
    rig.wait_for(cx, "sync-password-change-resume");
    rig.click_in(cx, "settings-panel", "sync-password-change-resume");
    rig.wait_for(cx, "sync-password-set");
    assert_eq!(rig.stored_password(cx).as_deref(), Some(NEW));
    assert!(opens_data(cx, &rig.world, NEW));
}

#[gpui_kit::test]
fn a_sign_out_waits_for_the_running_sync(cx: &mut TestAppContext) {
    let rig = with_data_on_drive(cx, "");
    save_favorite(cx);
    rig.world.drive.hold(DriveOp::List);
    rig.click_in(cx, "settings-panel", "sync-now");
    rig.wait(cx, "the sync", |rig, _| rig.world.drive.is_waiting());
    rig.click_in(cx, "settings-panel", "sync-sign-out");
    rig.click_in(cx, "settings-panel", "sync-sign-out-confirm");
    for _ in 0..20 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // Still signed in while the sync runs.
    assert!(rig.exists(cx, "sync-auth-status"));
    rig.world.drive.release();
    rig.wait_for(cx, "sync-sign-in");
    assert!(!rig.exists(cx, "sync-sign-out-error"));
    // The account signed out of has nothing left to sync with.
    let files = rig.world.drive.names();
    save_favorite(cx);
    rig.frame(cx);
    assert_eq!(rig.world.drive.names(), files);
}

#[gpui_kit::test]
fn a_keyboard_opened_after_the_password_is_set_is_synced(cx: &mut TestAppContext) {
    let rig = with_data_on_drive(cx, r#"{"autoSync":true}"#);
    rig.click(cx, "settings-close");
    assert!(rig.config()["packsPulledOnce"].as_bool() != Some(true));
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    rig.click(cx, ("device-button", 0usize));
    // Set once the connect-time downloads have run.
    rig.wait(cx, "the downloads", |rig, _| rig.config()["packsPulledOnce"].as_bool() == Some(true));
}
