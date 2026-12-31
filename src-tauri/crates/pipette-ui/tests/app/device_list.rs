// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboards the Keyboard tab offers while one is open.

use gpui_kit::{ElementId, TestAppContext, px};

use crate::rig::{Rig, start};

const OWN: &str = "picker-device-/dev/hidraw-test";
const SECOND: &str = "picker-device-/dev/hidraw-twin";

fn id(id: &str) -> ElementId {
    ElementId::Name(id.to_owned().into())
}

fn wait_listed(rig: &Rig, cx: &mut TestAppContext, row: &str, listed: bool) {
    rig.wait(cx, row, |rig, cx| rig.exists(cx, id(row)) == listed);
}

#[gpui_kit::test]
fn the_keyboard_tab_follows_plugging_and_reads_another_keyboard(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click(cx, "picker-tab-keyboard");
    wait_listed(&rig, cx, OWN, true);
    assert!(!rig.exists(cx, id(SECOND)));

    rig.plug.set_twin(true);
    wait_listed(&rig, cx, SECOND, true);
    rig.click(cx, id(SECOND));
    rig.wait(cx, "the other keymap", |rig, cx| {
        rig.exists(cx, "picker-layer-label")
            && rig.label(cx, "picker-layer-label").ends_with("\u{2014} Virtual Keyboard")
    });

    // Back to the list, the second one pulled out.
    rig.click(cx, "picker-source-device");
    wait_listed(&rig, cx, SECOND, true);
    rig.plug.set_twin(false);
    wait_listed(&rig, cx, SECOND, false);
    assert!(rig.exists(cx, id(OWN)));
}

#[gpui_kit::test]
fn a_long_warning_wraps_inside_the_card(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    // The keyboard's id, the first Vial command of a load.
    rig.plug.fail_once(&[0xfe, 0x00]);
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    rig.click(cx, ("device-button", 0usize));
    rig.wait(cx, "the warning", |rig, cx| rig.exists(cx, "device-warning"));

    let card = rig.find(cx, "device-selector").bounds();
    let warning = rig.find(cx, "device-warning").bounds();
    assert!(card.contains(&warning.origin) && card.contains(&warning.bottom_right()), "{warning:?}");
    // One line is 16 px high; the text takes more than that.
    assert!(warning.size.height >= px(32.), "{warning:?}");
}
