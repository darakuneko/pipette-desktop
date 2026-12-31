// SPDX-License-Identifier: GPL-2.0-or-later
//! The key popover in headless windows: searching and picking for plain keys,
//! LT, mod-tap, LM and hex values, and how it closes.

mod common;
mod picker_support;

use std::sync::Arc;

use gpui_kit::test::TestWindowExt as _;

use gpui_kit::{AppContext as _, Bounds, Pixels, TestAppContext, point, px, size};
use picker_support::{Fixture, Shown, show, table};
use pipette_ui::picker::{KeyPopover, KeyPopoverProps, PopoverEvent};

type Ui = Fixture<Shown<KeyPopover, PopoverEvent>>;

const SIZE: (f32, f32) = (900., 800.);

fn anchor() -> Bounds<Pixels> {
    Bounds::new(point(px(400.), px(60.)), size(px(44.), px(44.)))
}

fn props(name: &str) -> KeyPopoverProps {
    let table = table();
    let code = table.deserialize(name);
    let mut props = KeyPopoverProps::new(table, anchor(), code);
    props.layers = 4;
    props
}

/// The popover on a key holding `name`, drawn and placed.
fn open(
    cx: &mut TestAppContext,
    build: fn(&mut gpui_kit::Window, &mut gpui_kit::App) -> gpui_kit::Entity<KeyPopover>,
) -> Ui {
    let ui: Ui = show(cx, SIZE, build);
    ui.frame(cx);
    ui
}

macro_rules! popover {
    ($cx:expr, $name:literal) => {
        open($cx, |window, cx| cx.new(|cx| KeyPopover::new("popover", props($name), window, cx)))
    };
}

/// Gives the popover the keycode its events ask for, and answers them.
fn apply(cx: &mut TestAppContext, ui: &Ui) -> Vec<PopoverEvent> {
    let events = ui.take(cx);
    for event in &events {
        let code = match event {
            PopoverEvent::Raw { code, .. } => *code,
            PopoverEvent::Select(keycode) => table().deserialize(&keycode.qmk_id),
            _ => continue,
        };
        ui.change(cx, |popover, _, cx| {
            let mut props = popover.props().clone();
            props.current = code;
            popover.set_props(props, cx);
        });
    }
    events
}

fn query(cx: &mut TestAppContext, ui: &Ui) -> Option<String> {
    let view = ui.view(cx);
    ui.with(cx, |_, cx| view.read(cx).model().query().map(|(q, _)| q.to_owned()))
}

/// Replaces the text of the focused input.
fn retype(cx: &mut TestAppContext, ui: &Ui, text: &str) {
    ui.press(cx, "secondary-a");
    ui.type_text(cx, text);
}

fn raw(code: &str, advance: bool) -> PopoverEvent {
    PopoverEvent::Raw { code: table().deserialize(code), advance }
}

#[gpui_kit::test]
fn a_plain_search_picks_and_is_done(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_A");
    // The box has the focus and holds the key's name.
    assert_eq!(query(cx, &ui).as_deref(), Some("A"));
    retype(cx, &ui, "esc");
    assert_eq!(query(cx, &ui).as_deref(), Some("esc"));
    ui.press_id(cx, "popover-result-KC_ESCAPE");
    let events = apply(cx, &ui);
    assert!(
        matches!(events.as_slice(), [PopoverEvent::Select(kc), PopoverEvent::Confirm] if kc.qmk_id == "KC_ESCAPE"),
        "{events:?}"
    );
    // The list gives way to the note of what was picked.
    assert!(ui.has(cx, "popover-close-hint"));
    assert_eq!(query(cx, &ui).as_deref(), Some("Esc"));
}

#[gpui_kit::test]
fn a_waiting_pick_is_applied_once_by_enter(cx: &mut TestAppContext) {
    let ui: Ui = open(cx, |window, cx| {
        let mut props = props("KC_A");
        props.settings.quick_select = false;
        cx.new(|cx| KeyPopover::new("popover", props, window, cx))
    });
    retype(cx, &ui, "tab");
    ui.press_id(cx, "popover-result-KC_TAB");
    assert_eq!(apply(cx, &ui), []);
    ui.press(cx, "enter");
    let events = apply(cx, &ui);
    assert!(
        matches!(events.as_slice(), [PopoverEvent::Select(kc), PopoverEvent::Confirm] if kc.qmk_id == "KC_TAB"),
        "{events:?}"
    );
}

#[gpui_kit::test]
fn lt_wraps_the_pick_with_its_layer(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_A");
    ui.press_id(cx, "popover-mode-lt");
    assert_eq!(apply(cx, &ui), [raw("LT0(KC_A)", false)]);
    ui.press_id(cx, "layer-btn-2");
    assert_eq!(apply(cx, &ui), [raw("LT2(KC_A)", false)]);
    ui.press_id(cx, "popover-result-KC_A");
    assert_eq!(apply(cx, &ui), [raw("LT2(KC_A)", true), PopoverEvent::Confirm]);
}

#[gpui_kit::test]
fn mod_tap_takes_modifiers_from_one_hand(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_B");
    ui.press_id(cx, "popover-mode-mod-tap");
    apply(cx, &ui);
    ui.press_id(cx, "mod-LSft");
    assert_eq!(apply(cx, &ui), [raw("LSFT_T(KC_B)", false)]);
    // The other hand is off while one has a modifier.
    ui.press_id(cx, "mod-RCtl");
    assert_eq!(apply(cx, &ui), []);
    ui.press_id(cx, "mod-LCtl");
    apply(cx, &ui);
    let view = ui.view(cx);
    let current = ui.with(cx, |_, cx| view.read(cx).model().current());
    assert_eq!(table().serialize(current), "C_S_T(KC_B)");
}

#[gpui_kit::test]
fn lm_picks_its_modifiers_with_the_strip(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_A");
    ui.press_id(cx, "popover-mode-lm");
    assert_eq!(apply(cx, &ui), [raw("LM0(0x0)", false)]);
    // No search while the strip picks.
    assert_eq!(query(cx, &ui), None);
    ui.press_id(cx, "layer-btn-1");
    apply(cx, &ui);
    ui.press_id(cx, "mod-LAlt");
    assert_eq!(apply(cx, &ui), [raw("LM1(MOD_LALT)", false)]);
    // Leaving LM clears the box.
    ui.press_id(cx, "popover-mode-lm");
    apply(cx, &ui);
    assert_eq!(query(cx, &ui).as_deref(), Some("NO"));
}

#[gpui_kit::test]
fn the_code_tab_applies_a_hex_value(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_A");
    ui.press_id(cx, "popover-tab-code");
    ui.press_id(cx, "popover-code-apply");
    assert_eq!(ui.take(cx), []);
    ui.press_id(cx, "popover-hex-input");
    retype(cx, &ui, "0029");
    ui.press(cx, "enter");
    assert_eq!(apply(cx, &ui), [raw("KC_ESCAPE", true)]);
    retype(cx, &ui, "zz");
    ui.press(cx, "enter");
    assert_eq!(ui.take(cx), []);
    retype(cx, &ui, "f000");
    assert!(ui.has(cx, "popover-code-note"));
    ui.press_id(cx, "popover-code-apply");
    assert_eq!(apply(cx, &ui), [PopoverEvent::Raw { code: 0xf000, advance: true }]);
}

#[gpui_kit::test]
fn escape_a_press_outside_and_the_button_close(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_A");
    ui.press(cx, "escape");
    assert_eq!(ui.take(cx), [PopoverEvent::Close]);
    ui.press_id(cx, "popover-close");
    assert_eq!(ui.take(cx), [PopoverEvent::Close]);
    ui.with(cx, |window, cx| {
        let down = gpui_kit::MouseDownEvent {
            button: gpui_kit::MouseButton::Left,
            position: point(px(20.), px(700.)),
            modifiers: gpui_kit::Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(gpui_kit::InputEvent::to_platform_input(down), cx);
    });
    assert_eq!(ui.take(cx), [PopoverEvent::Close]);
}

#[gpui_kit::test]
fn it_sits_below_its_key_or_above_it_without_room(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_ESCAPE");
    let bounds = ui.find(cx, "popover").bounds();
    assert_eq!(bounds.size.width, px(320.));
    assert_eq!(bounds.top(), anchor().bottom() + px(6.));
    assert_eq!(bounds.center().x, anchor().center().x);
    let low: Ui = open(cx, |window, cx| {
        let mut props = props("KC_A");
        props.anchor = Bounds::new(point(px(2.), px(740.)), size(px(44.), px(44.)));
        props.current_layer = Some(1);
        props.layer_names = Arc::new(vec!["Base".to_owned()]);
        cx.new(|cx| KeyPopover::new("popover", props, window, cx))
    });
    let bounds = low.find(cx, "popover").bounds();
    // The layer sidebar widens it, and it keeps off the window's edges.
    assert_eq!(bounds.size, size(px(376.), px(500.)));
    assert_eq!(bounds.bottom(), px(740. - 6.));
    low.press_id(cx, "popover-layer-2");
    assert_eq!(low.take(cx), [PopoverEvent::Layer(2)]);
}

#[gpui_kit::test]
fn undo_and_redo_are_offered_with_their_keycodes(cx: &mut TestAppContext) {
    let ui: Ui = open(cx, |window, cx| {
        let mut props = props("KC_A");
        props.previous = Some(5);
        props.next = Some(6);
        cx.new(|cx| KeyPopover::new("popover", props, window, cx))
    });
    assert_eq!(ui.label_of(cx, "popover-undo").as_deref(), Some("Undo KC_B"));
    ui.press_id(cx, "popover-undo");
    ui.press_id(cx, "popover-redo");
    assert_eq!(ui.take(cx), [PopoverEvent::Undo, PopoverEvent::Redo]);
}

#[gpui_kit::test]
fn enter_after_a_pick_does_not_pick_again(cx: &mut TestAppContext) {
    let ui: Ui = open(cx, |window, cx| {
        let mut props = props("KC_A");
        props.settings.close_on_select = false;
        cx.new(|cx| KeyPopover::new("popover", props, window, cx))
    });
    retype(cx, &ui, "tab");
    ui.press_id(cx, "popover-result-KC_TAB");
    assert_eq!(apply(cx, &ui).len(), 1);
    ui.press(cx, "enter");
    assert_eq!(apply(cx, &ui), []);
}

fn ui_focused(cx: &mut TestAppContext, ui: &Ui, id: &str) -> bool {
    let id = gpui_kit::ElementId::Name(id.to_owned().into());
    ui.with(cx, |window, _| window.try_find(id).is_some_and(|found| found.focused() == Some(true)))
}

#[gpui_kit::test]
fn enter_in_the_hex_box_confirms_a_waiting_pick(cx: &mut TestAppContext) {
    let ui = open(cx, |window, cx| {
        let mut props = props("KC_A");
        props.settings.quick_select = false;
        cx.new(|cx| KeyPopover::new("popover", props, window, cx))
    });
    retype(cx, &ui, "tab");
    ui.press_id(cx, "popover-result-KC_TAB");
    assert_eq!(apply(cx, &ui), []);
    ui.press_id(cx, "popover-tab-code");
    ui.press_id(cx, "popover-hex-input");
    retype(cx, &ui, "0029");
    ui.press(cx, "enter");
    let events = apply(cx, &ui);
    assert!(
        matches!(events.as_slice(), [PopoverEvent::Select(keycode), PopoverEvent::Confirm] if keycode.qmk_id == "KC_TAB"),
        "{events:?}"
    );
}

#[gpui_kit::test]
fn a_reset_search_takes_the_focus_again_after_a_layer_switch(cx: &mut TestAppContext) {
    let ui = open(cx, |window, cx| {
        let mut props = props("KC_A");
        props.current_layer = Some(0);
        cx.new(|cx| KeyPopover::new("popover", props, window, cx))
    });
    ui.press_id(cx, "popover-layer-1");
    assert_eq!(ui.take(cx), [PopoverEvent::Layer(1)]);
    ui.change(cx, |popover, _, cx| {
        let mut props = popover.props().clone();
        props.current = props.table.deserialize("KC_B");
        props.current_layer = Some(1);
        popover.set_props(props, cx);
    });
    assert_eq!(query(cx, &ui).as_deref(), Some("B"));
    assert!(ui_focused(cx, &ui, "popover-search-input"));
}

#[gpui_kit::test]
fn the_buttons_that_stay_keep_the_focus(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_A");
    ui.press_id(cx, "popover-mode-mod-tap");
    apply(cx, &ui);
    ui.press_id(cx, "mod-LCtl");
    assert_eq!(apply(cx, &ui), [raw("LCTL_T(KC_A)", false)]);
    // Tab goes on from the button, and Enter presses the next one.
    ui.press(cx, "tab");
    ui.press(cx, "enter");
    assert_eq!(apply(cx, &ui), [raw("C_S_T(KC_A)", false)]);
}

#[gpui_kit::test]
fn the_keys_stay_with_the_popover_when_the_focused_row_goes(cx: &mut TestAppContext) {
    let ui = open(cx, |window, cx| {
        let mut props = props("KC_A");
        props.settings.quick_select = false;
        props.previous = Some(5);
        cx.new(|cx| KeyPopover::new("popover", props, window, cx))
    });
    retype(cx, &ui, "tab");
    ui.press_id(cx, "popover-result-KC_TAB");
    ui.press_id(cx, "popover-undo");
    assert_eq!(ui.take(cx), [PopoverEvent::Undo]);
    ui.change(cx, |popover, _, cx| {
        let mut props = popover.props().clone();
        props.previous = None;
        popover.set_props(props, cx);
    });
    ui.press(cx, "enter");
    assert!(ui.take(cx).contains(&PopoverEvent::Confirm));
}

#[gpui_kit::test]
fn hex_text_not_applied_is_gone_after_leaving_the_code_tab(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_A");
    ui.press_id(cx, "popover-tab-code");
    ui.press_id(cx, "popover-hex-input");
    retype(cx, &ui, "0029");
    ui.press_id(cx, "popover-tab-key");
    ui.press_id(cx, "popover-tab-code");
    assert_eq!(ui.find(cx, "popover-hex-input").value(), Some("0004"));
    ui.press_id(cx, "popover-code-apply");
    assert_eq!(ui.take(cx), []);
}

#[gpui_kit::test]
fn a_resize_closes_and_a_move_does_not(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_A");
    ui.take(cx);
    // What a moved window reports: its bounds, with the same size.
    ui.with(cx, |window, cx| window.bounds_changed(cx));
    assert_eq!(ui.take(cx), []);
    cx.simulate_window_resize(ui.window.into(), size(px(700.), px(800.)));
    ui.frame(cx);
    assert_eq!(ui.take(cx), [PopoverEvent::Close]);
}

#[gpui_kit::test]
fn the_modifier_buttons_say_what_is_pressed_and_what_is_off(cx: &mut TestAppContext) {
    let ui = popover!(cx, "LCTL_T(KC_A)");
    for (group, label) in [("popover-mods-left", "Left modifiers"), ("popover-mods-right", "Right modifiers")]
    {
        let found = ui.find(cx, group);
        assert_eq!(found.role(), Some(gpui_kit::Role::Group));
        assert_eq!(found.label(), Some(label));
    }
    let pressed = ui.find(cx, "mod-LCtl");
    assert_eq!(pressed.checked(), Some(true));
    assert_ne!(pressed.disabled(), Some(true));
    let off = ui.find(cx, "mod-LSft");
    assert_eq!(off.checked(), Some(false));
    assert_ne!(off.disabled(), Some(true));
    let other_hand = ui.find(cx, "mod-RCtl");
    assert_eq!((other_hand.checked(), other_hand.disabled()), (Some(false), Some(true)));
}

#[gpui_kit::test]
fn a_cut_description_ends_in_an_ellipsis(cx: &mut TestAppContext) {
    let ui = popover!(cx, "KC_A");
    retype(cx, &ui, "bootloader");
    let view = ui.view(cx);
    let shown = ui.with(cx, |_, cx| view.read(cx).drawn_detail("QK_BOOT")).expect("the result is listed");
    assert!(shown.ends_with('\u{2026}'), "{shown:?}");
    // The cut text is shown in full over it.
    ui.hover_id(cx, "popover-result-QK_BOOT");
    ui.advance(cx, std::time::Duration::from_millis(300));
    assert!(ui.has(cx, "popover-bubble"));
    retype(cx, &ui, "a");
    let short = ui.with(cx, |_, cx| view.read(cx).drawn_detail("KC_A")).expect("the result is listed");
    assert!(!short.contains('\u{2026}'), "{short:?}");
}
