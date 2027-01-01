// SPDX-License-Identifier: GPL-2.0-or-later
//! What a start of the app shows on its own: the banner of a newer sync
//! format.

use gpui_kit::TestAppContext;
use pipette_drive::DriveApi as _;
use pipette_ui::state::app_state;

use crate::rig::start;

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
