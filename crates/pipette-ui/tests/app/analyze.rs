// SPDX-License-Identifier: GPL-2.0-or-later
//! The Analyze page in the app: opened from the device list, the status bar
//! and the typing view, Back to where the user was, and what goes on under it.

use gpui_kit::TestAppContext;
use pipette_session::TypingMode;
use pipette_ui::state::{TypingView, analyze_model, app_state, typing_model};

use crate::rig::{Rig, start};

fn view(cx: &mut TestAppContext) -> TypingView {
    cx.update(|cx| typing_model(cx).read(cx).shown(cx))
}

fn wait_page(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the Analyze page", |rig, cx| rig.exists(cx, "analyze-page"));
}

/// Asks for the unlock with `button`, gives it and waits for `shown`.
fn enter(rig: &Rig, cx: &mut TestAppContext, button: &'static str, shown: &'static str) {
    rig.click(cx, button);
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the typing view", |rig, cx| rig.exists(cx, shown));
}

#[gpui_kit::test]
fn the_tab_of_the_device_list_opens_the_page_and_back_returns_to_it(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, "tab-analyze"));
    rig.click(cx, "tab-analyze");
    wait_page(&rig, cx);
    assert!(!rig.exists(cx, "tab-keyboard"));
    rig.click(cx, "analyze-back");
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    assert!(!rig.exists(cx, "analyze-page"));
}

#[gpui_kit::test]
fn the_status_bar_opens_the_page_over_the_keyboard_and_back_returns_to_the_keymap(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click(cx, "status-analyze-button");
    wait_page(&rig, cx);
    assert!(!rig.exists(cx, "status-bar"));
    assert!(!rig.exists(cx, "primary-pane"));
    rig.click(cx, "analyze-back");
    rig.wait(cx, "the keymap", |rig, cx| rig.exists(cx, "primary-pane") && rig.exists(cx, "status-bar"));
}

#[gpui_kit::test]
fn back_returns_to_the_typing_test(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    enter(&rig, cx, "typing-test-button", "typing-test");
    rig.click(cx, "status-view-analytics");
    wait_page(&rig, cx);
    rig.wait(cx, "the test to end", |rig, cx| rig.snapshot(cx).matrix.typing != Some(TypingMode::Test));
    rig.click(cx, "analyze-back");
    rig.wait(cx, "the typing test", |rig, cx| rig.exists(cx, "typing-test"));
    assert_eq!(view(cx), TypingView::Test);
}

#[gpui_kit::test]
fn the_typing_view_menu_opens_the_page_and_back_returns_to_the_view(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    enter(&rig, cx, "view-only-button", "typing-view-only");
    rig.click(cx, "typing-view-only");
    rig.click(cx, "typing-view-analyze");
    wait_page(&rig, cx);
    assert_eq!(view(cx), TypingView::Editor);
    rig.click(cx, "analyze-back");
    rig.wait(cx, "the typing view", |rig, cx| rig.exists(cx, "typing-view-only"));
}

#[gpui_kit::test]
fn a_keyboard_unplugged_under_the_page_shows_the_list_and_the_page_returns_with_it(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click(cx, "status-analyze-button");
    wait_page(&rig, cx);
    rig.plug.unplug();
    rig.wait(cx, "the device list", |rig, cx| {
        rig.exists(cx, "tab-keyboard") && !rig.exists(cx, "analyze-page")
    });
    rig.plug.plug_in();
    rig.wait(cx, "the keyboard again", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    rig.click(cx, ("device-button", 0usize));
    wait_page(&rig, cx);
}

#[gpui_kit::test]
fn recording_goes_on_under_the_page(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"typingRecordingConsentAccepted": true}"#);
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().expect("a keyboard").uid();
    rig.record(cx, &uid);
    rig.click(cx, "status-analyze-button");
    wait_page(&rig, cx);
    // Waits for the count to go up.
    rig.tap(cx, 0, 2);
}

#[gpui_kit::test]
fn the_timeline_of_a_run_opens_the_typing_test_with_its_history(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click(cx, "status-analyze-button");
    wait_page(&rig, cx);
    cx.update(|cx| {
        analyze_model(cx).update(cx, |model, cx| model.open_timeline("a-run".to_owned(), cx));
    });
    rig.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the history", |rig, cx| rig.exists(cx, "typing-history"));
    assert_eq!(view(cx), TypingView::Test);
    cx.update(|cx| assert!(app_state(cx).session.read(cx).snapshot().keyboard.is_some()));
}

/// The footer of the quick edit is its widest: its controls must not lie over
/// each other, or Done would open the page.
#[gpui_kit::test]
fn done_of_the_quick_edit_is_not_under_the_analyze_button(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click(cx, "quick-edit-button");
    let done = rig.find(cx, "quick-edit-button").bounds();
    let analyze = rig.find(cx, "status-analyze-button").bounds();
    assert!(done.origin.x + done.size.width < analyze.origin.x, "{done:?} {analyze:?}");
    rig.click(cx, "quick-edit-button");
    assert!(rig.exists(cx, "language-select") && !rig.exists(cx, "analyze-page"));
}
