// SPDX-License-Identifier: GPL-2.0-or-later
//! The unlock dialog, held keys and the lock.

use gpui_kit::TestAppContext;
use pipette_ui::state::app_state;

use crate::rig::start;

#[gpui_kit::test]
fn unlocks_by_holding_the_keys_and_locks_again(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    assert!(!rig.plug.unlocked());
    assert!(!rig.exists(cx, "unlock-dialog"));

    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.request_unlock(cx));
    });
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    assert!(rig.exists(cx, "unlock-keyboard"));
    assert!(!rig.exists(cx, "unlock-missing-keys"));
    // Escape does not close it.
    rig.press(cx, "escape");
    assert!(rig.exists(cx, "unlock-dialog"));

    rig.unlock(cx);
    rig.wait(cx, "the dialog gone", |rig, cx| !rig.exists(cx, "unlock-dialog"));
    assert!(rig.plug.unlocked());

    rig.click(cx, "menu-button");
    // The virtual keyboard has no layout options: the panel has one tab.
    assert!(!rig.exists(cx, "overlay-tabs"));
    rig.click(cx, "lock-button");
    rig.wait(cx, "the lock", |rig, _| !rig.plug.unlocked());
}
