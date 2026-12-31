// SPDX-License-Identifier: GPL-2.0-or-later
//! What a start of the app shows on its own: the team's notices and the
//! banner of a newer sync format.

use gpui_kit::TestAppContext;
use pipette_drive::DriveApi as _;
use pipette_ui::state::app_state;
use pipette_ui::state::settings_notices;

use crate::rig::{set_notices, start};

const NOTICES: &str = r#"{"notifications":[{"title":"Hello","body":"A new release.","type":"info","publishedAt":"2026-10-05T00:00:00Z"}]}"#;

#[gpui_kit::test]
fn a_start_without_network_goes_on(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    cx.update(settings_notices::fetch_at_startup);
    for _ in 0..20 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    rig.frame(cx);
    assert!(!rig.exists(cx, "notification-modal"));
    rig.click(cx, "settings-button");
    assert!(rig.exists(cx, "settings-tab-about"));
}

#[gpui_kit::test]
fn a_notice_is_shown_until_it_is_closed_and_then_not_again(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    cx.update(|cx| {
        set_notices(cx, Ok(NOTICES));
        settings_notices::fetch_at_startup(cx);
    });
    rig.wait_for(cx, "notification-modal-close");
    assert!(rig.config()["lastNotificationSeen"].as_str().is_none_or(str::is_empty));
    rig.click(cx, "notification-modal-close");
    rig.wait(cx, "the mark", |rig, _| {
        rig.config()["lastNotificationSeen"].as_str() == Some("2026-10-05T00:00:00Z")
    });
    assert!(!rig.exists(cx, "notification-modal-close"));
}

#[gpui_kit::test]
fn a_newer_sync_format_on_drive_raises_the_banner(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    let drive = std::sync::Arc::clone(&rig.world.drive);
    cx.update(|cx| {
        app_state(cx)
            .backend()
            .block_on(async move {
                drive.memory.create("sync-format-v999.json".to_owned(), "{}".to_owned()).await
            })
            .unwrap()
            .unwrap();
    });
    rig.open_sync_settings(cx);
    rig.sign_in(cx);
    rig.wait_for(cx, "sync-update-banner");
    rig.click(cx, "settings-close");
    rig.click(cx, gpui_kit::ElementId::from((gpui_kit::ElementId::from("sync-update-banner"), "close")));
    assert!(!rig.exists(cx, "sync-update-banner"));
}
