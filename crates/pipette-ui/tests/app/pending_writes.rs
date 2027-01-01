// SPDX-License-Identifier: GPL-2.0-or-later
//! The quit waits for the background tasks that write the user's files.
//!
//! The test's executor runs a background task only when it is told to, so a
//! save stays pending for as long as the test says, as on a slow disk.

use std::time::Duration;

use gpui_kit::TestAppContext;
use pipette_keyboard_stores::list_snapshots;
use pipette_ui::state::app_state;
use tokio::task::JoinHandle;

use crate::rig::{Rig, start};

/// Longer than the rest of a quit takes.
const HELD: Duration = Duration::from_millis(500);

/// Saves the connected keyboard's layout and starts the quit sequence before
/// the save has run.
fn save_and_quit(rig: &Rig, cx: &mut TestAppContext, deadline: Option<Duration>) -> JoinHandle<()> {
    rig.connect(cx);
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.save("one", None, cx));
        let backend = app_state(cx).backend();
        if let Some(deadline) = deadline {
            backend.set_quit_deadline(deadline);
        }
        backend.quit_sequence()
    })
}

#[gpui_kit::test]
fn the_quit_waits_for_a_save_that_is_still_pending(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    let sequence = save_and_quit(&rig, cx, None);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    std::thread::sleep(HELD);
    assert!(!sequence.is_finished(), "the quit did not wait for the save");

    rig.wait(cx, "the end of the quit", |_, _| sequence.is_finished());
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    assert_eq!(list_snapshots(&stores, &uid).unwrap().len(), 1);
    assert!(!rig.user_data().join("quit-pending.json").exists());
}

#[gpui_kit::test]
fn a_save_that_does_not_end_holds_the_quit_no_longer_than_its_deadline(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    let sequence = save_and_quit(&rig, cx, Some(HELD / 2));
    std::thread::sleep(HELD * 4);
    assert!(sequence.is_finished());
    let marker = std::fs::read_to_string(rig.user_data().join("quit-pending.json")).unwrap();
    assert!(marker.contains("fileWrites"), "{marker}");
}
