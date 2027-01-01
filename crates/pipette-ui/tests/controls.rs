// SPDX-License-Identifier: GPL-2.0-or-later
//! Buttons, the icon button, the toggle, the tabs, the text input, the
//! confirm button and the banner, driven by pointer and keyboard.

mod common;

use std::time::Duration;

use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Role, SharedString, TestAppContext, Window, div, px};

use common::{Host, init, open};
use pipette_ui::assets::IconName;
use pipette_ui::components::{
    Banner, BannerTone, Button, ButtonVariant, ConfirmAction, ConfirmButton, ERROR_DISMISS, IconButton,
    TabBar, TabPanel, TextInput, Toggle, new_input_state,
};

#[derive(Default)]
struct Presses {
    first: usize,
    off: usize,
    last: usize,
}

fn buttons(_: &mut Presses, _: &mut Window, cx: &mut Context<Host<Presses>>) -> gpui_kit::AnyElement {
    let host = cx.entity();
    let count = |pick: fn(&mut Presses) -> &mut usize| {
        let host = host.clone();
        move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
            host.update(cx, |host, cx| {
                *pick(&mut host.state) += 1;
                cx.notify();
            })
        }
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            Button::new("first", "First").variant(ButtonVariant::Primary).on_click(count(|s| &mut s.first)),
        )
        .child(Button::new("off", "Off").disabled(true).on_click(count(|s| &mut s.off)))
        .child(IconButton::new("last", IconName::X, "Close").on_click(count(|s| &mut s.last)))
        .into_any_element()
}

#[gpui_kit::test]
fn buttons_answer_the_pointer_and_the_keyboard(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Presses::default(), buttons);

    let first = ui.find(cx, "first");
    assert_eq!(first.role(), Some(Role::Button));
    assert_eq!(first.label(), Some("First"));
    assert_eq!(ui.find(cx, "off").disabled(), Some(true));
    assert_eq!(ui.find(cx, "last").label(), Some("Close"));
    // `px-3 py-1.5` around a 20px line.
    assert_eq!(first.bounds().size.height, px(32.));

    ui.click(cx, "first");
    ui.click(cx, "off");
    ui.click(cx, "last");
    assert_eq!(ui.read(cx, |s| (s.first, s.off, s.last)), (1, 0, 1));
}

#[gpui_kit::test]
fn tab_skips_a_disabled_button_and_enter_and_space_press(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Presses::default(), buttons);

    ui.press(cx, "tab");
    assert!(ui.focused(cx, "first"));
    ui.press(cx, "tab");
    assert!(ui.focused(cx, "last"));
    ui.press(cx, "shift-tab");
    assert!(ui.focused(cx, "first"));

    ui.press(cx, "enter");
    ui.press(cx, "space");
    assert_eq!(ui.read(cx, |s| s.first), 2);
}

#[derive(Default)]
struct Switches {
    on: bool,
    locked: bool,
}

fn switches(state: &mut Switches, _: &mut Window, cx: &mut Context<Host<Switches>>) -> gpui_kit::AnyElement {
    let host = cx.entity();
    let other = cx.entity();
    div()
        .child(Toggle::new("switch", "Launch at Login", state.on).on_change(move |on, _, cx| {
            host.update(cx, |host, cx| {
                host.state.on = on;
                cx.notify();
            })
        }))
        .child(
            Toggle::new("locked", "Locked", state.locked)
                .disabled(true)
                .on_change(move |on, _, cx| other.update(cx, |host, _| host.state.locked = on)),
        )
        .into_any_element()
}

#[gpui_kit::test]
fn a_toggle_flips_by_click_and_space(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Switches::default(), switches);
    let switch = ui.find(cx, "switch");
    assert_eq!(switch.role(), Some(Role::Switch));
    assert_eq!(switch.label(), Some("Launch at Login"));
    assert_eq!(switch.checked(), Some(false));
    assert_eq!(switch.bounds().size, gpui_kit::size(px(36.), px(20.)));

    ui.click(cx, "switch");
    assert_eq!(ui.find(cx, "switch").checked(), Some(true));
    ui.press(cx, "space");
    assert_eq!(ui.find(cx, "switch").checked(), Some(false));
    ui.press(cx, "enter");
    assert!(ui.read(cx, |s| s.on));

    ui.click(cx, "locked");
    assert!(!ui.read(cx, |s| s.locked));
    assert_eq!(ui.find(cx, "locked").disabled(), Some(true));
}

struct Tabs {
    active: SharedString,
}

fn tabs(state: &mut Tabs, _: &mut Window, cx: &mut Context<Host<Tabs>>) -> gpui_kit::AnyElement {
    let host = cx.entity();
    let active = state.active.clone();
    div()
        .child(TabBar::new("settings", active.clone()).tab("tools", "Tools").tab("about", "About").on_change(
            move |tab, _, cx| {
                let tab = tab.clone();
                host.update(cx, |host, cx| {
                    host.state.active = tab;
                    cx.notify();
                })
            },
        ))
        .child(TabPanel::new("panel", active.clone(), active.clone()).child(active))
        .into_any_element()
}

#[gpui_kit::test]
fn tabs_select_by_click_and_keyboard(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Tabs { active: "tools".into() }, tabs);
    assert_eq!(ui.find(cx, "settings").role(), Some(Role::TabList));
    let tools = ui.find(cx, "settings-tab-tools");
    assert_eq!((tools.role(), tools.label(), tools.selected()), (Some(Role::Tab), Some("Tools"), Some(true)));
    assert_eq!(ui.find(cx, "settings-tab-about").selected(), Some(false));
    assert_eq!(ui.find(cx, "panel").role(), Some(Role::TabPanel));

    ui.click(cx, "settings-tab-about");
    assert_eq!(ui.find(cx, "settings-tab-about").selected(), Some(true));
    assert_eq!(ui.find(cx, "panel").label(), Some("about"));

    ui.press(cx, "shift-tab");
    assert!(ui.focused(cx, "settings-tab-tools"));
    ui.press(cx, "enter");
    assert_eq!(ui.read(cx, |s| s.active.clone()), "tools");
}

struct Form {
    input: Option<Entity<InputState>>,
    disabled: bool,
}

fn form(state: &mut Form, window: &mut Window, cx: &mut Context<Host<Form>>) -> gpui_kit::AnyElement {
    let input = state.input.get_or_insert_with(|| new_input_state(window, cx)).clone();
    div()
        .flex()
        .flex_col()
        .w(px(200.))
        .child(Button::new("before", "Before"))
        .child(
            TextInput::new("search", &input, "Search packs").placeholder("Search").disabled(state.disabled),
        )
        .into_any_element()
}

#[gpui_kit::test]
fn the_text_input_takes_text_and_shows_its_label(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Form { input: None, disabled: false }, form);
    let search = ui.find(cx, "search");
    assert_eq!(search.role(), Some(Role::TextInput));
    assert_eq!(search.label(), Some("Search packs"));
    assert_eq!(search.bounds().size.height, px(30.));

    ui.press(cx, "tab");
    ui.press(cx, "tab");
    assert!(ui.focused(cx, "search"));
    ui.with(cx, |window, cx| gpui_kit::test::TestWindowExt::input(window, "tokyo", cx));
    ui.press(cx, "backspace");
    assert_eq!(ui.find(cx, "search").value(), Some("toky"));
    ui.press(cx, "shift-tab");
    assert!(ui.focused(cx, "before"));
}

#[gpui_kit::test]
fn a_disabled_text_input_keeps_its_text(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Form { input: None, disabled: true }, form);
    ui.click(cx, "search");
    ui.with(cx, |window, cx| gpui_kit::test::TestWindowExt::input(window, "x", cx));
    assert_eq!(ui.find(cx, "search").value().unwrap_or_default(), "");
}

#[derive(Default)]
struct Deletion {
    confirm: ConfirmAction,
    deleted: usize,
}

fn deletion(state: &mut Deletion, _: &mut Window, cx: &mut Context<Host<Deletion>>) -> gpui_kit::AnyElement {
    let host = cx.entity();
    ConfirmButton::new("delete", "Delete", "Confirm Delete", state.confirm.confirming)
        .on_click(move |_, _, cx| {
            host.update(cx, |host, cx| {
                if host.state.confirm.trigger() {
                    host.state.deleted += 1;
                }
                cx.notify();
            })
        })
        .into_any_element()
}

#[gpui_kit::test]
fn the_confirm_button_runs_on_the_second_press(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Deletion::default(), deletion);
    assert_eq!(ui.find(cx, "delete").label(), Some("Delete"));
    ui.click(cx, "delete");
    assert_eq!(ui.find(cx, "delete").label(), Some("Confirm Delete"));
    assert_eq!(ui.read(cx, |s| s.deleted), 0);
    ui.press(cx, "enter");
    assert_eq!(ui.read(cx, |s| s.deleted), 1);
    assert_eq!(ui.find(cx, "delete").label(), Some("Delete"));

    let mut confirm = ConfirmAction::default();
    assert!(!confirm.trigger());
    confirm.reset();
    assert!(!confirm.confirming);
}

struct Errors {
    message: Option<SharedString>,
}

fn errors(state: &mut Errors, _: &mut Window, cx: &mut Context<Host<Errors>>) -> gpui_kit::AnyElement {
    let host = cx.entity();
    div()
        .child(Banner::new("warning", BannerTone::Warning, "Dummy mode"))
        .children(state.message.clone().map(|message| {
            Banner::new("error", BannerTone::Error, message).dismiss_after(ERROR_DISMISS).on_dismiss(
                move |_, cx| {
                    host.update(cx, |host, cx| {
                        host.state.message = None;
                        cx.notify();
                    })
                },
            )
        }))
        .into_any_element()
}

#[gpui_kit::test]
fn an_error_banner_closes_by_its_button_or_by_itself(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Errors { message: Some("Save failed".into()) }, errors);
    let warning = ui.find(cx, "warning");
    assert_eq!((warning.role(), warning.label()), (Some(Role::Status), Some("Dummy mode")));
    let error = ui.find(cx, "error");
    assert_eq!((error.role(), error.label()), (Some(Role::Alert), Some("Save failed")));

    // A redraw keeps the time running; another message starts it again.
    ui.advance(cx, Duration::from_secs(9));
    ui.host.update(cx, |host, cx| {
        host.state.message = Some("Load failed".into());
        cx.notify();
    });
    ui.frame(cx);
    ui.advance(cx, Duration::from_secs(9));
    assert!(ui.exists(cx, "error"));
    ui.advance(cx, Duration::from_secs(2));
    assert!(!ui.exists(cx, "error"));

    ui.host.update(cx, |host, cx| {
        host.state.message = Some("Again".into());
        cx.notify();
    });
    ui.frame(cx);
    ui.click_part(cx, "error", "close");
    assert!(!ui.exists(cx, "error"));
}
