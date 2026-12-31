// SPDX-License-Identifier: GPL-2.0-or-later
//! The tabbed picker in headless windows: picking with the mouse and the
//! keyboard, its tabs, its bubbles and what it draws again.

mod common;
mod picker_support;

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::test::{ClickOptions, TestWindowExt as _};
use gpui_kit::{AppContext as _, Modifiers, TestAppContext};
use picker_support::{PickerUi, editor_props, show};
use pipette_ui::picker::categories::ViewType;
use pipette_ui::picker::entries::{ComboEntry, EntryKind, MacroAction, TapDanceEntry};
use pipette_ui::picker::{Picker, PickerEvent, PickerProps};

const SIZE: (f32, f32) = (1224., 640.);

fn open(cx: &mut TestAppContext) -> PickerUi {
    show(cx, SIZE, |window, cx| cx.new(|cx| Picker::new("picker", editor_props(), window, cx)))
}

fn with_props(cx: &mut TestAppContext, ui: &PickerUi, change: impl FnOnce(&mut PickerProps)) {
    ui.change(cx, |picker, _, cx| {
        let mut props = picker.props().clone();
        change(&mut props);
        picker.set_props(props, cx);
    });
}

/// The picked keycodes' names among the events, which are drained.
fn picked(cx: &mut TestAppContext, ui: &PickerUi) -> Vec<String> {
    ui.take(cx)
        .into_iter()
        .filter_map(|event| match event {
            PickerEvent::Picked(keycode) => Some(keycode.qmk_id.to_string()),
            _ => None,
        })
        .collect()
}

fn tab(cx: &mut TestAppContext, ui: &PickerUi) -> String {
    let view = ui.view(cx);
    ui.with(cx, |_, cx| view.read(cx).tab().to_string())
}

#[gpui_kit::test]
fn a_click_picks_keys_and_both_halves(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.press_id(cx, "pick-KC_A");
    assert_eq!(picked(cx, &ui), ["KC_A"]);
    for (half, expected) in [("shifted", "KC_EXLM"), ("base", "KC_1")] {
        ui.click_part(cx, "pick-KC_1", half);
        assert_eq!(picked(cx, &ui), [expected]);
    }
    // The ANSI keyboard is drawn, at the size of its keys.
    let space = ui.find(cx, "pick-KC_SPACE").bounds();
    assert_eq!(space.size, gpui_kit::size(gpui_kit::px(296.), gpui_kit::px(44.)));
    ui.press_id(cx, "picker-tab-layers");
    assert_eq!(tab(cx, &ui), "layers");
    ui.press_id(cx, "pick-MO(1)");
    let events = ui.take(cx);
    assert!(events.contains(&PickerEvent::TabChanged), "{events:?}");
    assert!(!events.contains(&PickerEvent::Background), "{events:?}");
}

#[gpui_kit::test]
fn a_click_beside_the_controls_is_the_background(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.with(cx, |window, cx| {
        let options = ClickOptions::new().with_offset(gpui_kit::point(gpui_kit::px(6.), gpui_kit::px(600.)));
        window.click_with_options("picker", options, cx);
    });
    ui.frame(cx);
    assert_eq!(ui.take(cx), [PickerEvent::Background]);
}

#[gpui_kit::test]
fn enter_confirms_without_picking_again(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.press_id(cx, "pick-KC_Q");
    assert_eq!(picked(cx, &ui), ["KC_Q"]);
    // The clicked tile holds the focus; Enter must not click it again.
    ui.press(cx, "enter");
    assert_eq!(ui.take(cx), [PickerEvent::Confirm]);
    ui.press(cx, "tab");
    ui.press(cx, "enter");
    assert_eq!(ui.take(cx), [PickerEvent::Confirm]);
    // Space presses the focused tile.
    ui.press(cx, "space");
    assert_eq!(picked(cx, &ui).len(), 1);
}

#[gpui_kit::test]
fn modifiers_select_among_several(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.with(cx, |window, cx| {
        let options = ClickOptions::new().with_modifiers(Modifiers::control());
        window.click_with_options("pick-KC_A", options, cx);
    });
    ui.frame(cx);
    let events = ui.take(cx);
    let [PickerEvent::Background, PickerEvent::MultiSelect { index, code, ctrl, shift, numbers }] =
        events.as_slice()
    else {
        panic!("{events:?}");
    };
    assert!(*ctrl && !*shift);
    assert_eq!(*code, 4);
    assert_eq!(numbers[*index], 4);
    // While tiles are selected, a plain click selects too.
    with_props(cx, &ui, |props| props.selecting = true);
    ui.press_id(cx, "pick-KC_B");
    let events = ui.take(cx);
    assert!(
        matches!(events.as_slice(), [PickerEvent::MultiSelect { code: 5, ctrl: false, .. }]),
        "{events:?}"
    );
}

#[gpui_kit::test]
fn a_double_click_right_after_opening_is_ignored(cx: &mut TestAppContext) {
    let ui = open(cx);
    let double = |cx: &mut TestAppContext| {
        ui.with(cx, |window, cx| window.double_click("pick-KC_A", cx));
        ui.frame(cx);
        ui.take(cx).iter().filter(|event| matches!(event, PickerEvent::DoublePicked(_))).count()
    };
    assert_eq!(double(cx), 0);
    ui.advance(cx, Duration::from_millis(500));
    assert_eq!(double(cx), 1);
}

#[gpui_kit::test]
fn the_chosen_tab_comes_back_when_it_is_offered_again(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.press_id(cx, "picker-tab-layers");
    with_props(cx, &ui, |props| props.mask_only = true);
    assert_eq!(tab(cx, &ui), "basic");
    assert!(!ui.has(cx, "picker-tab-layers"));
    with_props(cx, &ui, |props| props.mask_only = false);
    assert_eq!(tab(cx, &ui), "layers");
    // The modifiers of an LM key are a tab of their own.
    with_props(cx, &ui, |props| props.lm_mode = true);
    assert_eq!(tab(cx, &ui), "lm-mods");
    ui.press_id(cx, "pick-MOD_LSFT");
    assert_eq!(picked(cx, &ui), ["MOD_LSFT"]);
}

#[gpui_kit::test]
fn a_language_and_a_theme_change_reach_the_tiles(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.press_id(cx, "picker-tab-layers");
    assert_eq!(ui.label_of(cx, "picker-tab-layers").as_deref(), Some("Layers"));
    let body = serde_pack(r#"{"keycodes":{"layers":"レイヤー","group":{"layerMO":"一時"}}}"#);
    ui.with(cx, |_, cx| {
        pipette_ui::i18n::set_catalog(pipette_i18n::Catalog::with_pack("test", &body), cx);
    });
    ui.frame(cx);
    assert_eq!(ui.label_of(cx, "picker-tab-layers").as_deref(), Some("レイヤー"));
    ui.with(cx, |_, cx| {
        pipette_ui::theme::set_selection(pipette_ui::theme::ThemeSelection::Dark, cx);
    });
    ui.frame(cx);
    assert!(ui.has(cx, "pick-MO(1)"));
}

fn serde_pack(text: &str) -> pipette_js_json::Value {
    pipette_js_json::parse(text).expect("the pack is JSON")
}

#[gpui_kit::test]
fn the_keycode_bubble_waits_and_leaves_the_pane_alone(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.hover_id(cx, "pick-KC_ENTER");
    assert!(!ui.has(cx, "keycode-bubble"));
    let view = ui.view(cx);
    // A frame as the app draws it, which keeps cached views: the test
    // helpers' frames draw everything anew.
    let draw = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        ui.with(cx, |window, cx| {
            window.draw(cx).clear(cx);
            view.read(cx).pane_renders(cx)
        })
    };
    let before = draw(cx);
    cx.executor().advance_clock(Duration::from_millis(300));
    // Opening the bubble renders no tile again.
    assert_eq!(draw(cx), before);
    ui.frame(cx);
    assert_eq!(ui.label_of(cx, "keycode-bubble").as_deref(), Some("KC_ENTER"));
    ui.hover_id(cx, "picker-tab-basic");
    assert!(!ui.has(cx, "keycode-bubble"));
}

fn entries_props() -> PickerProps {
    let mut props = editor_props();
    props.entries.macros =
        Some(Arc::from(vec![vec![MacroAction::Text("Hello".into()), MacroAction::Delay(100.)], Vec::new()]));
    props.entries.tap_dance = Some(Arc::from(vec![TapDanceEntry {
        on_tap: 4,
        on_hold: 0,
        on_double_tap: 0,
        on_tap_hold: 0,
        tapping_term: 200,
    }]));
    props.entries.combo =
        Some(Arc::from(vec![ComboEntry { key1: 4, key2: 5, key3: 0, key4: 0, output: 6 }; 14]));
    props.entry_hover = true;
    props
}

#[gpui_kit::test]
fn entry_tiles_pick_open_and_show_their_entry(cx: &mut TestAppContext) {
    let ui: PickerUi =
        show(cx, SIZE, |window, cx| cx.new(|cx| Picker::new("picker", entries_props(), window, cx)));
    ui.press_id(cx, "picker-tab-macro");
    ui.take(cx);
    ui.press_id(cx, "macro-tile-0");
    assert_eq!(picked(cx, &ui), ["M0"]);
    ui.hover_id(cx, "macro-tile-0");
    ui.advance(cx, Duration::from_millis(300));
    let label = ui.label_of(cx, "entry-hover-bubble").expect("the entry bubble is open");
    assert_eq!(label, "M0, Tx Hello, W 100ms");
    // An entry with nothing shows no bubble.
    ui.hover_id(cx, "macro-tile-1");
    ui.advance(cx, Duration::from_millis(300));
    assert!(!ui.has(cx, "entry-hover-bubble"));
    ui.press_id(cx, "picker-tab-combo");
    ui.take(cx);
    ui.press_id(cx, "combo-tile-13");
    assert_eq!(ui.take(cx), [PickerEvent::OpenEntry { kind: EntryKind::Combo, index: 13 }]);
    // Twelve tiles to a row, square.
    let (first, second_row) = (ui.find(cx, "combo-tile-0").bounds(), ui.find(cx, "combo-tile-12").bounds());
    assert_eq!(first.size.width, first.size.height);
    assert_eq!(first.left(), second_row.left());
    assert!(second_row.top() > first.bottom());
}

#[gpui_kit::test]
fn a_long_press_or_shift_f10_reorders_the_tabs(cx: &mut TestAppContext) {
    let ui = open(cx);
    // Shift+F10 on a focused tab.
    ui.press_id(cx, "picker-tab-layers");
    ui.press(cx, "shift-f10");
    let view = ui.view(cx);
    let reordering = |ui: &PickerUi, cx: &mut TestAppContext| {
        let view = view.clone();
        ui.with(cx, move |_, cx| view.read(cx).reordering())
    };
    assert!(reordering(&ui, cx));
    ui.press(cx, "left");
    let order = ui.take(cx).into_iter().rev().find_map(|event| match event {
        PickerEvent::TabOrderChanged(order) => order,
        _ => None,
    });
    assert_eq!(order.expect("the order was saved")[..2], ["layers", "basic"]);
    ui.press(cx, "enter");
    assert!(!reordering(&ui, cx));
    assert!(!ui.take(cx).contains(&PickerEvent::Confirm));
    // A long press on another tab opens the mode and selects the tab.
    ui.with(cx, |window, cx| {
        let at = window.find("picker-tab-user").bounds().center();
        let down = gpui_kit::MouseDownEvent {
            button: gpui_kit::MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(gpui_kit::InputEvent::to_platform_input(down), cx);
    });
    ui.advance(cx, Duration::from_millis(500));
    assert!(reordering(&ui, cx));
    assert_eq!(tab(cx, &ui), "user");
    ui.press(cx, "escape");
    assert!(!reordering(&ui, cx));
}

#[gpui_kit::test]
fn the_view_under_the_basic_tab_is_asked_for(cx: &mut TestAppContext) {
    let ui = open(cx);
    with_props(cx, &ui, |props| props.view = ViewType::List);
    assert!(ui.has(cx, "picker-view"));
    ui.press_id(cx, "picker-tab-user");
    assert!(!ui.has(cx, "picker-view"));
}

#[gpui_kit::test]
fn an_iso_enter_is_clicked_inside_its_shape(cx: &mut TestAppContext) {
    let ui = open(cx);
    with_props(cx, &ui, |props| props.view = ViewType::Iso);
    let bounds = ui.find(cx, "pick-KC_ENTER").bounds();
    assert_eq!(bounds.size, gpui_kit::size(gpui_kit::px(68.), gpui_kit::px(92.)));
    let click = |cx: &mut TestAppContext, x: f32, y: f32| {
        ui.with(cx, |window, cx| {
            let options = ClickOptions::new().with_offset(gpui_kit::point(gpui_kit::px(x), gpui_kit::px(y)));
            window.click_with_options("pick-KC_ENTER", options, cx);
        });
        ui.frame(cx);
        picked(cx, &ui)
    };
    // The notch at the lower left belongs to the key drawn there.
    assert_eq!(click(cx, 3., 80.), ["KC_NONUS_HASH"]);
    assert_eq!(click(cx, 3., 10.), ["KC_ENTER"]);
    assert_eq!(click(cx, 40., 80.), ["KC_ENTER"]);
}

#[gpui_kit::test]
fn a_long_group_wraps_inside_the_pane(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.press_id(cx, "picker-tab-system");
    let picker = ui.find(cx, "picker").bounds();
    let (first, last) = (ui.find(cx, "pick-JS_0").bounds(), ui.find(cx, "pick-JS_31").bounds());
    assert!(last.right() < picker.right(), "{last:?}");
    assert!(last.top() > first.top());
}
