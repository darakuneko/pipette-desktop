// SPDX-License-Identifier: GPL-2.0-or-later
//! The connecting view, the warnings and the errors, and layout options.

use std::time::Duration;

use gpui_kit::TestAppContext;
use pipette_services::events::Event;
use pipette_sync_runtime::{SyncDirection, SyncProgress, SyncStatus};
use pipette_ui::i18n::Translate as _;
use pipette_ui::state::{Inbound, app_state, drawn_keys};

use crate::rig::{Rig, start};
use crate::wire::Fault;

/// A keyboard definition with layout options.
const WITH_OPTIONS: &str = include_str!("../../../../../e2e-tauri/fixtures/e2e_test_001.json");

#[gpui_kit::test]
fn a_slow_keyboard_shows_the_connecting_view(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.plug.set_delay(Duration::from_millis(20));
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    rig.click(cx, ("device-button", 0usize));
    rig.wait(cx, "the connecting view", |rig, cx| rig.exists(cx, "connecting-overlay"));
    rig.plug.set_delay(Duration::ZERO);
    rig.wait(cx, "the keymap", |rig, cx| rig.exists(cx, "primary-pane"));
    assert!(!rig.exists(cx, "connecting-overlay"));
}

#[gpui_kit::test]
fn a_keyboard_that_cannot_be_opened_shows_an_error(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.plug.set_fault(Fault::NoOpen);
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    rig.click(cx, ("device-button", 0usize));
    rig.wait(cx, "the error", |rig, cx| rig.exists(cx, "device-error"));
    rig.click(cx, "device-error-close");
    rig.wait(cx, "the error gone", |rig, cx| !rig.exists(cx, "device-error"));
}

#[gpui_kit::test]
fn an_old_protocol_shows_a_warning(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.plug.set_fault(Fault::OldProtocol);
    rig.connect(cx);
    assert!(rig.exists(cx, "banner-protocol"));
}

#[gpui_kit::test]
fn a_layout_option_changes_the_keys_drawn(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    cx.update(|cx| drop(app_state(cx).session.read(cx).handle().open_dummy(WITH_OPTIONS.to_owned())));
    rig.wait(cx, "the dummy keyboard", |rig, cx| rig.exists(cx, "primary-pane"));
    assert!(rig.exists(cx, "banner-mode"));
    let drawn = |rig: &Rig, cx: &mut TestAppContext| drawn_keys(rig.snapshot(cx).keyboard.as_ref().unwrap());
    let before = drawn(&rig, cx);

    rig.click(cx, "menu-button");
    assert!(rig.exists(cx, "overlay-tabs"));
    // "Macro Pad", the first option, is a checkbox.
    rig.click(cx, ("layout-option", 0usize));
    rig.wait(cx, "the other keys", |rig, cx| drawn(rig, cx) != before);
}

#[gpui_kit::test]
fn the_status_bar_tells_the_sync_state(cx: &mut TestAppContext) {
    let rig = crate::rig::start(cx, "");
    rig.connect(cx);
    assert!(!rig.exists(cx, "sync-status"));
    for (status, key) in [
        (SyncStatus::Syncing, "statusBar.sync.syncing"),
        (SyncStatus::Success, "statusBar.sync.synced"),
        (SyncStatus::Partial, "statusBar.sync.partial"),
        (SyncStatus::Error, "statusBar.sync.error"),
    ] {
        let progress = SyncProgress::new(SyncDirection::Download, status);
        rig.inbound.send(Inbound::Service(Event::SyncProgress(progress))).unwrap();
        let shown = cx.update(|cx| cx.t(key));
        rig.wait(cx, key, |rig, cx| {
            rig.exists(cx, "sync-status") && rig.label(cx, "sync-status") == shown.as_ref()
        });
    }
}

#[gpui_kit::test]
fn the_device_list_shows_where_the_keyboard_focus_is(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    for id in ["data-button", "settings-button", "tab-keyboard", "tab-file", "tab-analyze"] {
        rig.tab_to(cx, id);
    }
    rig.tab_to(cx, ("device-button", 0usize));
    rig.tab_to(cx, "dummy-button");
    rig.click(cx, "tab-file");
    rig.tab_to(cx, "pipette-file-button");
}

#[gpui_kit::test]
fn the_dots_after_connecting_do_not_move_the_text(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.plug.set_delay(Duration::from_millis(100));
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    rig.click(cx, ("device-button", 0usize));
    rig.wait(cx, "the loading", |rig, cx| {
        rig.exists(cx, "connecting-title") && rig.label(cx, "connecting-title").starts_with("Connecting")
    });
    let seen: Vec<_> = (0..4)
        .map(|_| {
            cx.executor().advance_clock(Duration::from_millis(500));
            cx.run_until_parked();
            (rig.label(cx, "connecting-title"), rig.find(cx, "connecting-title").bounds())
        })
        .collect();
    rig.plug.set_delay(Duration::ZERO);
    assert!(seen.iter().any(|(label, _)| *label != seen[0].0), "the dots grew: {seen:?}");
    assert!(seen.iter().all(|(_, bounds)| *bounds == seen[0].1), "{seen:?}");
}

#[gpui_kit::test]
fn a_dummy_keyboard_has_the_settings_of_a_session(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    cx.update(|cx| drop(app_state(cx).session.read(cx).handle().open_dummy(WITH_OPTIONS.to_owned())));
    rig.wait(cx, "the dummy keyboard", |rig, cx| rig.exists(cx, "primary-pane"));
    rig.click(cx, "menu-button");
    rig.click(cx, "overlay-tabs-tab-tools");
    for row in [
        "overlay-layer-hover-preview-edit",
        "quick-select-row",
        "overlay-view-matrix-edit",
        "overlay-split-key-mode-row",
        "overlay-entry-hover-preview-row",
    ] {
        assert!(rig.exists(cx, row), "{row}");
    }

    // A change stays for this session, and nothing is written.
    let split = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let editor = app_state(cx).editor.clone();
            editor.read(cx).settings(cx).map(|s| s.prefs.split_key_mode.clone())
        })
    };
    assert_eq!(split(cx).as_deref(), Some("split"));
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.save_setting("splitKeyMode", pipette_js_json::Value::from("flat"), cx);
        });
    });
    assert_eq!(split(cx).as_deref(), Some("flat"));
    assert!(rig.snapshot(cx).settings.is_none());
}

/// The items of the status bar stand 12px from the `|` between them, which
/// takes no more than its own few pixels.
#[gpui_kit::test]
fn the_status_bar_keeps_its_items_close(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let name = rig.find(cx, "status-device-name").bounds();
    let next = rig.find(cx, "auto-advance-status").bounds();
    assert_eq!(next.left() - name.right(), gpui_kit::px(27.));
}
