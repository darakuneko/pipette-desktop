// SPDX-License-Identifier: GPL-2.0-or-later
//! Connecting and editing the keymap.

use gpui_kit::{ElementId, Modifiers, TestAppContext, point, px};
use pipette_session::Connection;
use pipette_ui::state::{app_state, walk_keys};

use crate::rig::start;

const KC_A: u16 = 0x04;
const KC_ESC: u16 = 0x29;
const KC_1: u16 = 0x1e;

#[gpui_kit::test]
fn connects_from_the_device_list(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
    assert_eq!(rig.label(cx, ("device-button", 0usize)), "Virtual Keyboard 7a79:f063");
    assert!(!rig.exists(cx, "status-bar"));

    rig.connect(cx);
    assert!(rig.exists(cx, "status-bar"));
    assert!(!rig.exists(cx, "connecting-overlay"));
    assert_eq!(rig.label(cx, "layer-label"), "Layer 0");
    assert_eq!(rig.plug.key(0, 0, 0), KC_ESC);
    let snapshot = rig.snapshot(cx);
    assert!(matches!(snapshot.connection, Connection::Connected { .. }));
    // At most one update of the entity for every frame.
    let updates = cx.update(|cx| app_state(cx).session.read(cx).updates());
    assert!(updates <= snapshot.revision);

    rig.click(cx, "disconnect-button");
    rig.wait(cx, "the device list again", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
}

#[gpui_kit::test]
fn changes_layers_and_renames_one(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();

    rig.click(cx, ("layer-num", 1usize));
    assert_eq!(cx.update(|cx| app_state(cx).editor.read(cx).layer()), 1);
    assert_eq!(rig.label(cx, "layer-label"), "Layer 1");

    rig.click(cx, ("layer-name", 1usize));
    assert!(rig.exists(cx, ("layer-name-input", 1usize)));
    rig.type_text(cx, "Nav");
    rig.press(cx, "enter");
    rig.wait(cx, "the new name", |rig, cx| rig.label(cx, "layer-label") == "Nav");
    rig.settled(cx);
    rig.wait(cx, "the settings file", |rig, _| {
        std::fs::read_to_string(rig.settings_file(&uid)).is_ok_and(|text| text.contains("\"Nav\""))
    });

    // Escape keeps the name.
    rig.click(cx, ("layer-name", 1usize));
    rig.type_text(cx, "x");
    rig.press(cx, "escape");
    assert_eq!(rig.label(cx, ("layer-name", 1usize)), "Nav");
}

#[gpui_kit::test]
fn swaps_keys_by_dragging_and_undoes(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let (a, b) = (rig.plug.key(0, 0, 0), rig.plug.key(0, 0, 1));
    assert_eq!((a, b), (KC_ESC, KC_1));

    rig.drag_keys(cx, (0, 0), (0, 1));
    rig.wait(cx, "the swap", |rig, _| rig.plug.key(0, 0, 0) == b && rig.plug.key(0, 0, 1) == a);
    rig.settled(cx);
    rig.wait(cx, "the undo step", |rig, cx| rig.snapshot(cx).history.undo.is_some());

    rig.click(cx, "undo-button");
    rig.wait(cx, "the undo", |rig, _| rig.plug.key(0, 0, 0) == a && rig.plug.key(0, 0, 1) == b);
    rig.settled(cx);
    rig.wait(cx, "the redo step", |rig, cx| rig.snapshot(cx).history.redo.is_some());

    // The keyboard shortcuts.
    rig.press(cx, "ctrl-shift-z");
    rig.wait(cx, "the redo", |rig, _| rig.plug.key(0, 0, 0) == b);
    rig.settled(cx);
    rig.press(cx, "ctrl-z");
    rig.wait(cx, "the undo", |rig, _| rig.plug.key(0, 0, 0) == a);
    rig.settled(cx);
    // Command does what Control does, as on macOS.
    rig.press(cx, "cmd-shift-z");
    rig.wait(cx, "the redo", |rig, _| rig.plug.key(0, 0, 0) == b);
    rig.settled(cx);
    rig.press(cx, "cmd-z");
    rig.wait(cx, "the undo", |rig, _| rig.plug.key(0, 0, 0) == a);
}

#[gpui_kit::test]
fn selects_keys_and_clears_the_selection(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let selected = |cx: &mut TestAppContext| cx.update(|cx| app_state(cx).editor.read(cx).selected());

    rig.click_key(cx, 0, 1);
    assert!(selected(cx).is_some());
    assert!(rig.exists(cx, "selected-keycode"));
    rig.press(cx, "escape");
    assert!(selected(cx).is_none());

    let control = Modifiers { control: true, ..Modifiers::default() };
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    let first = rig.key_at(cx, 1, 1);
    rig.click_point(cx, first, control);
    let last = rig.key_at(cx, 1, 4);
    rig.click_point(cx, last, shift);
    let multi = cx.update(|cx| app_state(cx).editor.read(cx).multi().count());
    assert_eq!(multi, 4);
    rig.press(cx, "escape");
    assert_eq!(cx.update(|cx| app_state(cx).editor.read(cx).multi().count()), 0);
}

#[gpui_kit::test]
fn copies_between_layers_and_pastes(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    // The source shows layer 0; layer 1 of the keymap is edited.
    rig.click(cx, ("layer-num", 1usize));

    // Onto the selected key: a key of the source gives it its keycode.
    rig.click_key(cx, 0, 2);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.assign(KC_A, cx));
    });
    rig.wait(cx, "the assignment", |rig, _| rig.plug.key(1, 0, 2) == KC_A);
    rig.settled(cx);
    // Auto Move selects the next key.
    let next = cx.update(|cx| app_state(cx).editor.read(cx).selected());
    assert!(matches!(next.map(|s| s.slot), Some(pipette_session::Slot::Key { row: 0, col: 3 })));
    rig.press(cx, "escape");

    // With nothing selected, keys of the source are picked and pasted.
    let (keyboard, source) = cx.update(|cx| {
        let keyboard = app_state(cx).session.read(cx).snapshot().keyboard.clone().unwrap();
        let walk = walk_keys(&keyboard, None);
        let order: Vec<u16> =
            walk.iter().map(|k| keyboard.keycode(0, k.row as u8, k.col as u8).unwrap() as u16).collect();
        (keyboard, order)
    });
    assert!(keyboard.layers() > 1);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.picked_click(1, &source, Default::default(), cx);
            let shift = pipette_ui::keyboard::ClickModifiers { shift: true, ctrl: false };
            editor.picked_click(2, &source, shift, cx);
        });
    });
    rig.frame(cx);
    rig.click_key(cx, 2, 1);
    rig.wait(cx, "the paste", |rig, _| {
        rig.plug.key(1, 2, 1) == source[1] && rig.plug.key(1, 2, 2) == source[2]
    });
    rig.settled(cx);
    assert!(!cx.update(|cx| app_state(cx).editor.read(cx).has_picked()));
    rig.press(cx, "secondary-z");
    rig.wait(cx, "the undo", |rig, _| rig.plug.key(1, 2, 1) != source[1]);
}

#[gpui_kit::test]
fn a_tile_of_the_picker_goes_to_the_selected_key(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click_key(cx, 0, 2);
    rig.click(cx, "pick-KC_A");
    rig.wait(cx, "the assignment", |rig, _| rig.plug.key(0, 0, 2) == KC_A);
    rig.settled(cx);
    // Auto Move selects the next key.
    let next = cx.update(|cx| app_state(cx).editor.read(cx).selected());
    assert!(matches!(next.map(|s| s.slot), Some(pipette_session::Slot::Key { row: 0, col: 3 })));
}

#[gpui_kit::test]
fn the_keyboard_tab_copies_a_key_of_another_layer(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.set_layer(1, cx));
    });
    rig.click(cx, "picker-tab-keyboard");
    rig.click(cx, "picker-device-/dev/hidraw-test");
    // The source has a layer of its own, whatever layer is edited.
    assert_eq!(rig.label(cx, "picker-layer-label"), "Layer 0");
    rig.click(cx, "picker-layer-1");
    assert_eq!(rig.label(cx, "picker-layer-label"), "Layer 1");
    rig.click(cx, "picker-layer-0");

    // Escape of layer 0 goes to the key selected on layer 1.
    rig.click_key(cx, 0, 2);
    let board = rig.find(cx, "picker-board").bounds();
    let first = board.origin + point(px(29.), px(29.));
    rig.click_point(cx, first, Modifiers::default());
    rig.wait(cx, "the copy", |rig, _| rig.plug.key(1, 0, 2) == KC_ESC);
}

#[gpui_kit::test]
fn zooms_the_keymap_and_opens_the_menu(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    let width =
        |rig: &crate::rig::Rig, cx: &mut TestAppContext| rig.find(cx, "primary-pane").bounds().size.width;
    let before = width(&rig, cx);
    rig.click(cx, "zoom-in-button");
    rig.wait(cx, "the scale", |rig, cx| width(rig, cx) > before);
    rig.click(cx, "scale-display");
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "80");
    rig.press(cx, "enter");
    rig.wait(cx, "the typed scale", |rig, cx| width(rig, cx) < before);
    rig.wait(cx, "the saved scale", |rig, _| {
        std::fs::read_to_string(rig.settings_file(&uid))
            .is_ok_and(|text| text.contains("\"keymapScale\": 0.8") || text.contains("\"keymapScale\":0.8"))
    });

    assert!(!rig.exists(cx, "overlay-panel"));
    rig.click(cx, "menu-button");
    assert!(rig.exists(cx, "overlay-panel"));
    rig.press(cx, "escape");
    assert!(!rig.exists(cx, "overlay-panel"));
}

/// Types `percent` as the keymap's zoom.
fn set_zoom(rig: &crate::rig::Rig, cx: &mut TestAppContext, percent: &str) {
    rig.click(cx, "scale-display");
    rig.press(cx, "secondary-a");
    rig.type_text(cx, percent);
    rig.press(cx, "enter");
}

#[gpui_kit::test]
fn an_enlarged_keymap_is_scrolled_sideways(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.resize(cx, 1280., 900.);
    set_zoom(&rig, cx, "200");
    rig.wait(cx, "a keyboard wider than its room", |rig, cx| {
        rig.find(cx, "primary-pane").bounds().size.width > rig.find(cx, "keymap-surface").bounds().size.width
    });

    let surface = rig.find(cx, "keymap-surface").bounds();
    let card = rig.find(cx, "primary-pane").bounds();
    assert!(card.left() >= surface.left(), "the left end is in reach: {card:?} in {surface:?}");
    rig.scroll_sideways(cx, "keymap-surface", -10_000.);
    let card = rig.find(cx, "primary-pane").bounds();
    assert!(card.right() <= surface.right() + px(1.), "the right end is in reach: {card:?} in {surface:?}");
}

/// At the window's smallest size the widest keyboard has less room than its
/// keys ask for.
#[gpui_kit::test]
fn the_palette_keyboard_fits_a_narrow_window(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    for width in [1440., 1280., 1100., 1000.] {
        rig.resize(cx, width, 900.);
        let room = rig.find(cx, "picker-pane-basic").bounds();
        let layout = rig.find(cx, "picker-layout").bounds();
        assert!(layout.left() >= room.left(), "{width}: {layout:?} in {room:?}");
        assert!(layout.right() <= room.right() + px(0.5), "{width}: {layout:?} in {room:?}");
        let (q, w) = (rig.find(cx, "pick-KC_Q").bounds(), rig.find(cx, "pick-KC_W").bounds());
        assert!((w.left() - q.right() - px(4.)).abs() < px(0.5), "{width}: {q:?} {w:?}");
    }
}

/// The macros fill one row and a part of the next.
#[gpui_kit::test]
fn the_tiles_of_a_short_row_are_as_large_as_the_others(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click(cx, "picker-tab-macro");
    let tile = |cx: &mut TestAppContext, index: usize| {
        rig.find(cx, ElementId::Name(format!("macro-tile-{index}").into())).bounds()
    };
    let (first, below) = (tile(cx, 0), tile(cx, 12));
    assert!(below.top() > first.bottom(), "the case needs a second row");
    assert!(!rig.exists(cx, "macro-tile-23"), "the case needs a short row");
    assert!((below.left() - first.left()).abs() < px(0.5), "{first:?} {below:?}");
    for (above, below) in [(0, 12), (1, 13), (2, 14)] {
        let (above, below) = (tile(cx, above), tile(cx, below));
        assert!((above.size.width - below.size.width).abs() < px(0.5), "{above:?} {below:?}");
        assert!((above.size.height - below.size.height).abs() < px(0.5), "{above:?} {below:?}");
        assert!((above.left() - below.left()).abs() < px(0.5), "{above:?} {below:?}");
    }
}

/// The accent frame lies over the card's own border.
#[gpui_kit::test]
fn a_layer_switch_frames_the_whole_card(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    assert!(!rig.exists(cx, "layer-switch-flash"));
    rig.click(cx, ("layer-num", 1usize));

    let ring = rig.find(cx, "layer-switch-flash").bounds();
    assert_eq!(ring, rig.find(cx, "primary-pane").bounds());
}

#[gpui_kit::test]
fn the_tabs_show_where_the_keyboard_focus_is(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.tab_to(cx, "picker-tab-layers");
    rig.click(cx, "menu-button");
    rig.tab_to(cx, "overlay-tabs-tab-tools");
}

#[gpui_kit::test]
fn a_renamed_layer_flashes_and_is_typed_on_a_line(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let row = ("layer-name", 1usize);
    rig.click(cx, row);
    let input = rig.find(cx, ("layer-name-input", 1usize)).bounds();
    assert!(input.size.height < rig.find(cx, row).bounds().size.height);
    assert!(!rig.exists(cx, "confirm-flash"));
    rig.type_text(cx, "Nav");
    rig.press(cx, "enter");
    assert!(rig.exists(cx, "confirm-flash"));
    cx.executor().advance_clock(std::time::Duration::from_secs(2));
    rig.press(cx, "escape");
    assert!(!rig.exists(cx, "confirm-flash"));
}

#[gpui_kit::test]
fn the_layer_list_slides_when_folded(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let width = |cx: &mut TestAppContext| rig.find(cx, "layer-panel-frame").bounds().size.width;
    let open = width(cx);
    rig.click(cx, "layer-panel-collapse");
    cx.executor().advance_clock(std::time::Duration::from_millis(100));
    rig.frame(cx);
    let halfway = width(cx);
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    rig.frame(cx);
    let folded = width(cx);
    assert!(folded < halfway && halfway < open, "{folded:?} {halfway:?} {open:?}");
}

#[gpui_kit::test]
fn a_narrow_status_bar_cuts_the_selects_short(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"zoomFactor": 130}"#);
    rig.connect(cx);
    rig.resize(cx, 1440., 900.);

    let bounds = |cx: &mut TestAppContext, id: &'static str| rig.find(cx, id).bounds();
    // `min-w-16` at the zoom: the selects give way down to it.
    let language = bounds(cx, "language-select");
    assert!(language.size.width < px(90.), "{language:?}");
    // No control is over another, and none leaves the window.
    let controls = [
        "language-select",
        "theme-select",
        "layout-select",
        "quick-edit-button",
        "status-analyze-button",
        "view-only-button",
        "typing-test-button",
        "typing-record-button",
        "disconnect-button",
    ]
    .map(|id| bounds(cx, id));
    for pair in controls.windows(2) {
        assert!(pair[0].right() <= pair[1].left(), "{pair:?}");
    }
    assert!(controls[8].right() <= bounds(cx, "status-bar").right(), "{:?}", controls[8]);
}
