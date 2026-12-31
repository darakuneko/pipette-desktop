// SPDX-License-Identifier: GPL-2.0-or-later
//! The form select and the upward select.

mod common;

use gpui_kit::prelude::*;
use gpui_kit::{Context, KeyDownEvent, Keystroke, Role, SharedString, TestAppContext, Window, div, px};

use common::{Fixture, Host, init, open};
use pipette_ui::components::{Button, Select, SelectKind, SelectOption};

struct Choice {
    value: SharedString,
    changes: usize,
    disabled: bool,
}

fn choice() -> Choice {
    Choice { value: "iso".into(), changes: 0, disabled: false }
}

fn options() -> Vec<SelectOption> {
    vec![
        SelectOption::new("ansi", "ANSI"),
        SelectOption::new("iso", "ISO"),
        SelectOption::new("jis", "JIS").tag("Write", true),
    ]
}

fn select(state: &mut Choice, cx: &mut Context<Host<Choice>>, kind: SelectKind) -> Select {
    let host = cx.entity();
    Select::new("view", "Basic Tab View", options(), state.value.clone())
        .kind(kind)
        .disabled(state.disabled)
        .on_change(move |value, _, cx| {
            let value = value.clone();
            host.update(cx, |host, cx| {
                host.state.value = value;
                host.state.changes += 1;
                cx.notify();
            })
        })
}

fn down(state: &mut Choice, _: &mut Window, cx: &mut Context<Host<Choice>>) -> gpui_kit::AnyElement {
    div()
        // Side by side, so that the open list covers nothing else.
        .flex()
        .items_start()
        .gap(px(200.))
        .child(select(state, cx, SelectKind::Form))
        .child(Button::new("after", "After"))
        .into_any_element()
}

fn up(state: &mut Choice, _: &mut Window, cx: &mut Context<Host<Choice>>) -> gpui_kit::AnyElement {
    div()
        .absolute()
        .right(px(10.))
        .bottom(px(10.))
        .child(select(state, cx, SelectKind::Footer))
        .into_any_element()
}

fn list_open(ui: &Fixture<Choice>, cx: &mut TestAppContext) -> bool {
    ui.find_part(cx, "view", "listbox").is_some()
}

fn value(ui: &Fixture<Choice>, cx: &mut TestAppContext) -> SharedString {
    ui.read(cx, |s| s.value.clone())
}

#[gpui_kit::test]
fn a_click_opens_and_a_press_on_an_option_picks(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, choice(), down);
    let trigger = ui.find(cx, "view");
    assert_eq!(trigger.role(), Some(Role::ComboBox));
    assert_eq!((trigger.label(), trigger.value()), (Some("Basic Tab View"), Some("ISO")));
    assert_eq!(trigger.expanded(), Some(false));

    ui.click(cx, "view");
    assert_eq!(ui.find(cx, "view").expanded(), Some(true));
    let list = ui.find_part(cx, "view", "listbox").expect("open");
    assert_eq!(list.role(), Some(Role::ListBox));
    assert!(list.bounds().top() > ui.find(cx, "view").bounds().bottom());
    let chosen = ui.find_part(cx, "view", "option-1").expect("ISO");
    assert_eq!((chosen.role(), chosen.selected()), (Some(Role::ListBoxOption), Some(true)));

    ui.click_part(cx, "view", "option-2");
    assert!(!list_open(&ui, cx));
    assert_eq!((value(&ui, cx).as_ref(), ui.find(cx, "view").value()), ("jis", Some("JIS")));
    assert!(ui.focused(cx, "view"));
}

#[gpui_kit::test]
fn the_keyboard_opens_moves_picks_and_cancels(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, choice(), down);
    ui.press(cx, "tab");
    assert!(ui.focused(cx, "view"));

    // Opens on the current value; the arrows stop at the ends.
    ui.press(cx, "down");
    assert!(list_open(&ui, cx));
    ui.press(cx, "down");
    ui.press(cx, "down");
    ui.press(cx, "enter");
    assert_eq!(value(&ui, cx), "jis");
    assert!(!list_open(&ui, cx));

    ui.press(cx, "home");
    ui.press(cx, "space");
    assert_eq!(value(&ui, cx), "ansi");
    ui.press(cx, "end");
    ui.press(cx, "up");
    ui.press(cx, "enter");
    assert_eq!(value(&ui, cx), "iso");

    ui.press(cx, "enter");
    ui.press(cx, "down");
    ui.press(cx, "escape");
    assert!(!list_open(&ui, cx));
    assert_eq!((value(&ui, cx).as_ref(), ui.read(cx, |s| s.changes)), ("iso", 3));
    assert!(ui.focused(cx, "view"));
}

#[gpui_kit::test]
fn a_held_enter_does_not_open(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, choice(), down);
    ui.press(cx, "tab");
    ui.with(cx, |window, cx| {
        let event = KeyDownEvent {
            keystroke: Keystroke::parse("enter").expect("a key"),
            is_held: true,
            prefer_character_input: false,
        };
        window.dispatch_event(gpui_kit::InputEvent::to_platform_input(event), cx);
    });
    ui.frame(cx);
    assert!(!list_open(&ui, cx));
}

#[gpui_kit::test]
fn losing_focus_or_pressing_elsewhere_closes_the_list(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, choice(), down);
    ui.click(cx, "view");
    ui.press(cx, "tab");
    assert!(!list_open(&ui, cx));
    assert!(ui.focused(cx, "after"));

    ui.click(cx, "view");
    assert!(list_open(&ui, cx));
    ui.click(cx, "after");
    assert!(!list_open(&ui, cx));

    // The trigger closes its own list.
    ui.click(cx, "view");
    ui.click(cx, "view");
    assert!(!list_open(&ui, cx));
    assert_eq!(ui.read(cx, |s| s.changes), 0);
}

#[gpui_kit::test]
fn a_disabled_select_does_not_open(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Choice { disabled: true, ..choice() }, down);
    assert_eq!(ui.find(cx, "view").disabled(), Some(true));
    ui.click(cx, "view");
    assert!(!list_open(&ui, cx));
    ui.press(cx, "tab");
    assert!(ui.focused(cx, "after"));
}

#[gpui_kit::test]
fn the_upward_select_opens_above_with_right_edges_aligned(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, choice(), up);
    ui.click(cx, "view");
    let trigger = ui.find(cx, "view").bounds();
    let list = ui.find_part(cx, "view", "listbox").expect("open").bounds();
    assert_eq!(trigger.top() - list.bottom(), px(4.));
    assert_eq!(list.right(), trigger.right());
    assert!(list.size.width >= trigger.size.width);
    ui.click_part(cx, "view", "option-0");
    assert_eq!(value(&ui, cx), "ansi");

    // Escape on a closed one is left to what is around it.
    ui.press(cx, "escape");
    assert!(ui.focused(cx, "view"));
}

fn alone(state: &mut Choice, _: &mut Window, cx: &mut Context<Host<Choice>>) -> gpui_kit::AnyElement {
    div().flex().child(select(state, cx, SelectKind::Form)).into_any_element()
}

#[gpui_kit::test]
fn tab_closes_the_list_even_when_the_focus_stays(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, choice(), alone);
    for key in ["tab", "shift-tab"] {
        ui.click(cx, "view");
        assert!(list_open(&ui, cx));
        ui.press(cx, key);
        assert!(!list_open(&ui, cx), "{key}");
        assert!(ui.focused(cx, "view"), "the only stop");
    }
}

fn footer_row(state: &mut Choice, _: &mut Window, cx: &mut Context<Host<Choice>>) -> gpui_kit::AnyElement {
    div()
        .absolute()
        .right(px(10.))
        .bottom(px(10.))
        .flex()
        .gap(px(200.))
        .child(Button::new("after", "After"))
        .child(select(state, cx, SelectKind::Footer))
        .into_any_element()
}

/// The footer's list is the app's own (`UpwardSelect`), not a native one: the
/// press that closes it reaches what is under it.
#[gpui_kit::test]
fn a_press_beside_the_footers_list_reaches_what_it_is_on(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, choice(), footer_row);
    ui.click(cx, "view");
    assert!(list_open(&ui, cx));
    ui.click(cx, "after");
    assert!(!list_open(&ui, cx));
    assert!(ui.focused(cx, "after"));
}
