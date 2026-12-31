// SPDX-License-Identifier: GPL-2.0-or-later
//! The connecting view, the warnings and the errors, and layout options.

use std::time::Duration;

use gpui_kit::TestAppContext;
use pipette_ui::state::{app_state, drawn_keys};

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
