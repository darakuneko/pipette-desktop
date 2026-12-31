// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing records of the Data window, on the analytics the services
//! build: the days listed, deleted, exported and imported.

use std::path::Path;

use gpui_kit::{ElementId, SharedString, TestAppContext};
use pipette_ui::state::app_state;
use tempfile::TempDir;

use crate::rig::{Rig, World, start, start_in};

const UID: &str = "0xA1";
const PASSWORD: &str = "violet harbor cactus 41 drum";
/// Noon on 2026-04-14 and on the day after, so that each is one local day in
/// any time zone of a test run.
const FIRST: i64 = 1_776_168_000_000;
const SECOND: i64 = FIRST + 86_400_000;

fn id(text: &str) -> ElementId {
    SharedString::from(text.to_owned()).into()
}

/// A device's day file of the keyboard `UID` with one minute on `day`, as
/// the cache is built from at a start.
fn seed_day(user_data: &Path, hash: &str, day: &str, minute_ts: i64) {
    let devices = user_data.join(format!("sync/keyboards/{UID}/devices/{hash}"));
    std::fs::create_dir_all(&devices).unwrap();
    let scope = format!(
        r#"{{"id":"s","kind":"scope","updated_at":1,"payload":{{"id":"sc{hash}","machineHash":"{hash}","osPlatform":"linux","osRelease":"6.8.0","osArch":"x64","keyboardUid":"{UID}","keyboardVendorId":1,"keyboardProductId":2,"keyboardProductName":"Board"}}}}"#
    );
    let minute = format!(
        r#"{{"id":"m{minute_ts}","kind":"minute-stats","updated_at":1,"payload":{{"scopeId":"sc{hash}","minuteTs":{minute_ts},"keystrokes":3,"activeMs":1,"intervalAvgMs":null,"intervalMinMs":null,"intervalP25Ms":null,"intervalP50Ms":null,"intervalP75Ms":null,"intervalMaxMs":null}}}}"#
    );
    std::fs::write(devices.join(format!("{day}.jsonl")), format!("{scope}\n{minute}\n")).unwrap();
}

/// The userData directory of a machine that has typed on two days: the app
/// is started once for its hash, and the cache is built again from the files
/// at the next start.
fn typed_on_two_days(cx: &mut TestAppContext) -> (TempDir, World) {
    let rig = start(cx, "");
    let hash = cx.update(|cx| app_state(cx).backend().services.analytics.machine_hash().unwrap());
    let (dir, world) = (rig.copy_user_data(), rig.world.clone());
    drop(rig);
    cx.quit();
    seed_day(dir.path(), &hash, "2026-04-14", FIRST);
    seed_day(dir.path(), &hash, "2026-04-15", SECOND);
    let cache = dir.path().join("local");
    for name in [
        "typing-analytics/sync_state.json",
        "typing-analytics.db",
        "typing-analytics.db-wal",
        "typing-analytics.db-shm",
    ] {
        let _ = std::fs::remove_file(cache.join(name));
    }
    (dir, world)
}

fn rows(rig: &Rig, cx: &mut TestAppContext, prefix: &str) -> Vec<String> {
    let dates = ["2026-04-14", "2026-04-15"];
    dates
        .into_iter()
        .filter(|date| rig.exists(cx, id(&format!("{prefix}{date}"))))
        .map(str::to_owned)
        .collect()
}

fn open_typing(rig: &Rig, cx: &mut TestAppContext) {
    rig.click(cx, "data-button");
    rig.wait_for(cx, "nav-local");
    rig.click(cx, "nav-local");
    rig.click(cx, "nav-local-typing");
    rig.wait(cx, "the keyboard", |rig, cx| rig.exists(cx, id("nav-typing-0xA1")));
    rig.click(cx, id("nav-typing-0xA1"));
}

#[gpui_kit::test]
fn chosen_days_are_deleted_and_the_rest_exported_and_imported(cx: &mut TestAppContext) {
    let (dir, world) = typed_on_two_days(cx);
    let cx = &mut cx.new_app();
    let rig = start_in(cx, dir, world);
    open_typing(&rig, cx);
    rig.wait(cx, "the days", |rig, cx| rows(rig, cx, "typing-row-").len() == 2);

    rig.click(cx, id("typing-select-2026-04-14"));
    rig.click(cx, "typing-delete-selected");
    rig.click(cx, "typing-delete-selected-confirm");
    rig.wait(cx, "the delete", |rig, cx| rows(rig, cx, "typing-row-") == ["2026-04-15"]);
    assert!(!rig.exists(cx, "typing-error"));

    let folder = TempDir::new().unwrap();
    rig.click(cx, "typing-select-all");
    rig.click(cx, "typing-export");
    cx.simulate_path_prompt_response(|_| Some(vec![folder.path().to_path_buf()]));
    rig.wait(cx, "the export", |rig, cx| {
        rig.exists(cx, "typing-import-status")
            && rig.label(cx, "typing-import-status") == "Exported 1 day(s)."
    });
    let exported: Vec<_> =
        std::fs::read_dir(folder.path()).unwrap().map(|entry| entry.unwrap().path()).collect();
    assert_eq!(exported.len(), 1, "{exported:?}");

    rig.click(cx, "typing-import");
    cx.simulate_path_prompt_response(|_| Some(exported.clone()));
    rig.wait(cx, "the import", |rig, cx| {
        rig.label(cx, "typing-import-status").starts_with("Imported 1 day(s).")
    });
    assert_eq!(rows(&rig, cx, "typing-row-"), ["2026-04-15"]);
}

#[gpui_kit::test]
fn another_devices_days_are_hidden_only_once_confirmed(cx: &mut TestAppContext) {
    // Another device's day file, which the cache is built from at the start.
    let dir = TempDir::new().unwrap();
    seed_day(dir.path(), "remotedevice", "2026-04-14", FIRST);
    let rig = start_in(cx, dir, World::new());
    rig.open_sync_settings(cx);
    rig.sign_in(cx);
    rig.save_password(cx, PASSWORD);
    rig.wait_for(cx, "sync-password-set");
    rig.click(cx, "settings-close");

    rig.click(cx, "data-button");
    rig.wait_for(cx, "nav-sync");
    rig.click(cx, "nav-sync");
    rig.wait_for(cx, "nav-sync-typing");
    rig.click(cx, "nav-sync-typing");
    rig.click(cx, id("nav-sync-typing-0xA1"));
    let device = "nav-sync-typing-0xA1-remotedevice";
    rig.wait(cx, "the device", |rig, cx| rig.exists(cx, id(device)));
    rig.click(cx, id(device));
    rig.wait(cx, "the days", |rig, cx| rows(rig, cx, "typing-row-") == ["2026-04-14"]);
    assert!(!rig.exists(cx, "typing-import"));

    let ranges =
        rig.user_data().join(format!("sync/keyboards/{UID}/devices/remotedevice/deleted-ranges.json"));
    rig.click(cx, "typing-delete-all");
    assert!(!ranges.exists());
    rig.click(cx, "typing-delete-all-confirm");
    rig.wait(cx, "the delete", |rig, cx| rig.exists(cx, "typing-empty"));
    assert!(ranges.exists());
}
