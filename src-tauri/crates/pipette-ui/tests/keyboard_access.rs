// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard widget without a pointer: the focused cursor, and the buttons
//! a screen reader sees.

mod common;
mod keyboard_support;

use common::init;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, KeyDownEvent, Keystroke, Role, TestAppContext, VisualTestContext, point, px};
use keyboard_support::*;
use pipette_ui::keyboard::{ClickModifiers, KeyboardEvent, Part};

#[gpui_kit::test]
fn arrows_move_a_cursor_and_enter_clicks(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    kb.ui.press(cx, "tab");
    assert!(kb.ui.focused(cx, "kb"));
    let cursor = |cx: &mut TestAppContext| kb.read(cx, |view| view.cursor());
    kb.ui.press(cx, "home");
    assert_eq!(cursor(cx), Some(PLAIN));
    for (key, slot) in [("right", SECOND), ("right", MASKED), ("left", SECOND), ("down", TURNED)] {
        kb.ui.press(cx, key);
        assert_eq!(cursor(cx), Some(slot), "{key}");
    }
    kb.ui.press(cx, "end");
    assert_eq!(cursor(cx), Some(TURNED_WIDE), "the lowest key");
    kb.ui.press(cx, "home");
    kb.ui.press(cx, "left");
    assert_eq!(cursor(cx), Some(PLAIN), "nothing lies further left");
    assert_eq!(kb.events(cx), []);

    kb.ui.press(cx, "home");
    kb.ui.press(cx, "right");
    kb.ui.press(cx, "right");
    kb.ui.press(cx, "enter");
    kb.ui.press(cx, "alt-enter");
    kb.ui.press(cx, "ctrl-space");
    kb.ui.press(cx, "shift-enter");
    let with = |cx: &mut TestAppContext, part, ctrl, shift| {
        kb.clicked_with(cx, MASKED, part, ClickModifiers { ctrl, shift })
    };
    let clicks = [
        with(cx, Part::Outer, false, false),
        with(cx, Part::Inner, false, false),
        with(cx, Part::Outer, true, false),
        with(cx, Part::Outer, false, true),
    ];
    assert_eq!(acts(kb.events(cx)), clicks);
    kb.ui.press(cx, "f2");
    let double = kb.double_clicked(cx, MASKED, Part::Outer);
    assert_eq!(acts(kb.events(cx)), [double]);
}

#[gpui_kit::test]
fn the_cursor_starts_on_the_selected_key(cx: &mut TestAppContext) {
    init(cx);
    let mut selected = props();
    selected.marks.selected = Some(ISO);
    let kb = Kb::open(cx, selected);
    kb.ui.press(cx, "tab");
    kb.ui.press(cx, "enter");
    let clicked = kb.clicked(cx, ISO, Part::Outer);
    assert_eq!(acts(kb.events(cx)), [clicked]);
}

#[gpui_kit::test]
fn a_read_only_keyboard_is_no_tab_stop(cx: &mut TestAppContext) {
    init(cx);
    let mut read_only = props();
    read_only.options.read_only = true;
    let kb = Kb::open(cx, read_only);
    kb.ui.press(cx, "tab");
    kb.ui.press(cx, "enter");
    assert_eq!(kb.events(cx), []);
}

#[gpui_kit::test]
fn a_screen_reader_finds_a_button_for_every_key(cx: &mut TestAppContext) {
    init(cx);
    let mut selected = props();
    selected.marks.selected = Some(SECOND);
    let kb = Kb::open(cx, selected);
    let node = |index: usize| ElementId::from(("key", index));
    let found =
        |cx: &mut TestAppContext, index: usize| kb.ui.with(cx, |window, _| window.try_find(node(index)));
    // The buttons cost nothing while no screen reader listens.
    assert!(found(cx, 0).is_none());
    VisualTestContext::from_window(kb.ui.window.into(), cx).simulate_accessibility_activation();
    kb.ui.frame(cx);

    let group = kb.ui.find(cx, "kb");
    assert_eq!((group.role(), group.label()), (Some(Role::Group), Some("Keymap")));
    let first = found(cx, 0).expect("a button");
    assert_eq!((first.role(), first.label()), (Some(Role::Button), Some("Esc")));
    assert_eq!(found(cx, 2).expect("a button").label(), Some("LT 1 Space"));
    assert_eq!(found(cx, 1).expect("a button").selected(), Some(true));
    let count = kb.read(cx, |view| view.scene().shapes.len());
    assert!(found(cx, count - 1).is_some() && found(cx, count).is_none());
    // Each button lies over its key.
    let bounds = kb.read(cx, |view| view.key_bounds(PLAIN)).expect("drawn");
    assert!((first.bounds().center().x - bounds.center().x).abs() < gpui_kit::px(1.));
}

#[gpui_kit::test]
fn the_cursor_goes_where_the_owner_moves_the_selection(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let at = kb.at(cx, PLAIN, Part::Outer);
    kb.click(cx, at);
    kb.events(cx);
    kb.set_props(cx, |props| props.marks.selected = Some(SECOND));
    kb.ui.press(cx, "enter");
    let clicked = kb.clicked(cx, SECOND, Part::Outer);
    assert_eq!(kb.events(cx), [clicked]);
    // Arrows move it on; marks that keep the selection leave it there.
    kb.ui.press(cx, "right");
    kb.set_props(cx, |props| props.marks.pressed = set(&[ISO]));
    assert_eq!(kb.read(cx, |view| view.cursor()), Some(MASKED));
}

#[gpui_kit::test]
fn a_held_key_acts_once_and_other_keys_reach_the_app(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    kb.ui.press(cx, "tab");
    for key in ["ctrl-enter", "space", "f2"] {
        let keystroke = Keystroke::parse(key).expect("a key");
        kb.dispatch(cx, KeyDownEvent { keystroke, is_held: true, prefer_character_input: false });
    }
    assert_eq!(kb.events(cx), []);

    // The cursor is on a plain key: Alt has no use there, and F2 takes none
    // of Ctrl, Cmd or Shift.
    kb.ui.host.update(cx, |host, _| host.state.typed.clear());
    let left = ["alt-enter", "alt-f2", "ctrl-f2", "shift-f2", "shift-left", "ctrl-left", "ctrl-z"];
    let left = [&left[..], &["ctrl-shift-z", "ctrl-y", "escape", "a", "delete", "pageup"]].concat();
    for key in &left {
        kb.ui.press(cx, key);
    }
    let taken = ["left", "up", "home", "end", "enter", "space", "f2", "ctrl-space", "ctrl-shift-enter"];
    for key in taken {
        kb.ui.press(cx, key);
    }
    let typed = kb.ui.read(cx, |screen| screen.typed.clone());
    assert_eq!(typed, left);
}

#[gpui_kit::test]
fn a_keyboard_without_keyboard_access_leaves_every_key(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    kb.ui.press(cx, "tab");
    assert!(kb.ui.focused(cx, "kb"));
    // Turned off while focused, it gives the focus up.
    kb.set_props(cx, |props| props.options.keyboard_access = false);
    kb.ui.host.update(cx, |host, _| host.state.typed.clear());
    for key in ["tab", "space", "enter", "left"] {
        kb.ui.press(cx, key);
    }
    assert_eq!(kb.events(cx), []);
    // The pointer still works, and takes no focus.
    let at = kb.at(cx, PLAIN, Part::Outer);
    kb.click(cx, at);
    let clicked = kb.clicked(cx, PLAIN, Part::Outer);
    assert_eq!(acts(kb.events(cx)), [clicked]);
    assert!(!kb.ui.focused(cx, "kb"));
}

/// One position drawn twice.
const TWICE: &str = r#"[["0,0", "0,1", {"x": 1}, "0,1", "0,2"], ["1,0"]]"#;

#[gpui_kit::test]
fn each_copy_of_a_repeated_position_is_its_own_key(cx: &mut TestAppContext) {
    init(cx);
    let mut twice = props();
    twice.keys = keys(TWICE);
    let kb = Kb::open(cx, twice);
    let first = kb.at(cx, SECOND, Part::Outer);
    let second = first + point(px(108.), px(0.));
    kb.move_to(cx, second, None);
    let hovered = kb.events(cx);
    let [KeyboardEvent::HoverStart { slot: SECOND, shape: 2, bounds, .. }] = hovered[..] else {
        panic!("{hovered:?}")
    };
    assert!(bounds.contains(&second) && !bounds.contains(&first));
    kb.click(cx, second);
    let events = acts(kb.events(cx));
    assert!(
        matches!(events[..], [KeyboardEvent::Click { shape: 2, bounds: clicked, .. }] if clicked == bounds),
        "{events:?}"
    );

    kb.ui.press(cx, "home");
    let mut shapes = Vec::new();
    for _ in 0..3 {
        kb.ui.press(cx, "right");
        shapes.extend(kb.read(cx, |view| view.cursor_shape()));
    }
    assert_eq!(shapes, [1, 2, 3]);
    kb.ui.press(cx, "left");
    kb.ui.press(cx, "enter");
    let events = acts(kb.events(cx));
    assert!(
        matches!(events[..], [KeyboardEvent::Click { shape: 2, bounds: clicked, .. }] if clicked == bounds),
        "{events:?}"
    );
}

/// The accessibility tree: its size, and how often it names the tap/hold key.
fn tree(kb: &Kb, cx: &mut TestAppContext) -> (usize, usize) {
    kb.ui.with(cx, |window, _| {
        let tree = window.debug_a11y_tree_json().unwrap_or_default();
        (tree.len(), tree.matches("LT 1 Space").count())
    })
}

#[gpui_kit::test]
fn a_screen_reader_keeps_the_keys_and_finds_every_action(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    VisualTestContext::from_window(kb.ui.window.into(), cx).simulate_accessibility_activation();
    kb.ui.frame(cx);
    let full = tree(&kb, cx);
    assert!(full.1 > 0, "{full:?}");
    // A frame for something else must not drop the keyboard from the tree.
    kb.change(cx, |_| ());
    kb.ui.host.update(cx, |_, cx| cx.notify());
    kb.draw_changes(cx);
    assert_eq!(tree(&kb, cx), full);

    let shape = |cx: &mut TestAppContext, slot| kb.shape(cx, slot).0;
    let label = |cx: &mut TestAppContext, id: &'static str, at: usize| {
        let node = kb.ui.with(cx, |window, _| window.try_find(ElementId::from((id, at))));
        node.map(|node| (node.role(), node.label().map(str::to_owned)))
    };
    let button = |name: &str| Some((Some(Role::Button), Some(name.to_owned())));
    let masked = shape(cx, MASKED);
    for (id, name) in [
        ("key", "LT 1 Space"),
        ("key-edit", "Edit LT 1 Space"),
        ("key-inner", "Space"),
        ("key-inner-edit", "Edit Space"),
    ] {
        assert_eq!(label(cx, id, masked), button(name), "{id}");
    }
    // The inner button lies over the inner rectangle.
    let at = kb.at(cx, MASKED, Part::Inner);
    let inner = kb.ui.with(cx, |window, _| window.find(ElementId::from(("key-inner", masked))).bounds());
    assert!(inner.contains(&at) && !inner.contains(&kb.at(cx, MASKED, Part::Outer)));
    let plain = shape(cx, PLAIN);
    assert_eq!(label(cx, "key-edit", plain), button("Edit Esc"));
    assert_eq!(label(cx, "key-inner", plain), None);

    kb.set_props(cx, |props| props.options.read_only = true);
    assert_eq!(label(cx, "key", masked), button("LT 1 Space"));
    assert_eq!(label(cx, "key-edit", masked), None);
    assert_eq!(label(cx, "key-inner", masked), None);
}

/// A click gives the keyboard the focus, and a key pressed after it (Escape,
/// Undo) must not draw the ring there, which would read as a selected key.
#[gpui_kit::test]
fn the_keys_after_a_click_draw_no_ring(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let ringed = |cx: &mut TestAppContext| {
        let view = kb.view(cx);
        kb.ui.with(cx, |window, cx| view.read(cx).ringed(window))
    };
    let at = kb.at(cx, PLAIN, Part::Outer);
    kb.click(cx, at);
    kb.ui.press(cx, "escape");
    assert!(!ringed(cx));
    // The arrows move the cursor, which shows where it is.
    kb.ui.press(cx, "right");
    assert!(ringed(cx));
    // A press of the pointer takes it off again.
    kb.click(cx, at);
    kb.ui.press(cx, "escape");
    assert!(!ringed(cx));
}
