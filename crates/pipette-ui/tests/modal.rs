// SPDX-License-Identifier: GPL-2.0-or-later
//! The modal shell: focus, Escape, the backdrop and its sizes.

mod common;

use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Role, SharedString, TestAppContext, Window, div, point, px};

use common::{Fixture, Host, init, open, open_sized, part};
use pipette_ui::components::{
    Button, Modal, ModalHeader, Select, SelectOption, TextInput, Tooltip, new_input_state,
};
use pipette_ui::metrics::{MODAL_2XL, MODAL_SM};

#[derive(Default)]
struct Dialogs {
    outer: bool,
    inner: bool,
    ignore_backdrop: bool,
    escape_from_input: bool,
    wide: bool,
    behind: usize,
    input: Option<Entity<InputState>>,
    choice: SharedString,
}

fn choice(value: SharedString, cx: &mut Context<Host<Dialogs>>) -> impl IntoElement + use<> {
    let host = cx.entity();
    let options =
        ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"].map(|id| SelectOption::new(id, id.to_uppercase()));
    Tooltip::new(
        "choice-tip",
        "Pick one",
        Select::new("choice", "Choice", options.to_vec(), value).on_change(move |value, _, cx| {
            let value = value.clone();
            host.update(cx, |host, cx| {
                host.state.choice = value;
                cx.notify();
            })
        }),
    )
}

fn dialogs(
    state: &mut Dialogs,
    window: &mut Window,
    cx: &mut Context<Host<Dialogs>>,
) -> gpui_kit::AnyElement {
    let input = state.input.get_or_insert_with(|| new_input_state(window, cx)).clone();
    let host = cx.entity();
    let set = |change: fn(&mut Dialogs)| {
        let host = host.clone();
        move |_: &mut Window, cx: &mut gpui_kit::App| {
            host.update(cx, |host, cx| {
                change(&mut host.state);
                cx.notify();
            })
        }
    };
    let click = |change: fn(&mut Dialogs)| {
        let run = set(change);
        move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| run(window, cx)
    };

    let outer = state.outer.then(|| {
        let close = set(|s| s.outer = false);
        let mut modal = Modal::new("dialog", "Settings")
            .width(if state.wide { MODAL_2XL } else { MODAL_SM })
            .on_close(close)
            .child(ModalHeader::new("Settings", "dialog-close", set(|s| s.outer = false)))
            .child(TextInput::new("name", &input, "Name"))
            .child(choice(state.choice.clone(), cx))
            .child(Button::new("more", "More").on_click(click(|s| s.inner = true)));
        if state.ignore_backdrop {
            modal = modal.ignore_backdrop();
        }
        if state.escape_from_input {
            modal = modal.escape_from_input();
        }
        if state.wide {
            modal = modal.wide();
        }
        modal
    });
    let inner = state.inner.then(|| {
        Modal::new("nested", "Confirm")
            .width(MODAL_SM)
            .on_close(set(|s| s.inner = false))
            .child(Button::new("nested-ok", "OK").on_click(click(|s| s.inner = false)))
    });
    div()
        .size_full()
        .child(Button::new("opener", "Open").on_click(click(|s| s.outer = true)))
        .child(Button::new("behind", "Behind").on_click(click(|s| s.behind += 1)))
        .children(outer)
        .children(inner)
        .into_any_element()
}

fn opened(cx: &mut TestAppContext, state: Dialogs) -> Fixture<Dialogs> {
    init(cx);
    let ui = open(cx, state, dialogs);
    ui.click(cx, "opener");
    assert!(ui.exists(cx, "dialog"));
    ui
}

#[gpui_kit::test]
fn focus_moves_in_stays_in_and_goes_back(cx: &mut TestAppContext) {
    let ui = opened(cx, Dialogs::default());
    let dialog = ui.find(cx, "dialog");
    assert_eq!((dialog.role(), dialog.label()), (Some(Role::Dialog), Some("Settings")));
    assert!(ui.focused(cx, "dialog"));
    assert_eq!(ui.find(cx, "dialog-close").label(), Some("Close"));

    for expected in ["dialog-close", "name", "choice", "more", "dialog-close"] {
        ui.press(cx, "tab");
        assert!(ui.focused(cx, expected), "tab to {expected}");
    }
    ui.press(cx, "shift-tab");
    assert!(ui.focused(cx, "more"));

    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "dialog"));
    assert!(ui.focused(cx, "opener"));
}

#[gpui_kit::test]
fn the_close_button_and_the_backdrop_close(cx: &mut TestAppContext) {
    let ui = opened(cx, Dialogs::default());
    ui.click(cx, "dialog-close");
    assert!(!ui.exists(cx, "dialog"));

    ui.click(cx, "opener");
    // A press inside the panel keeps it, one outside closes it.
    ui.click(cx, "dialog");
    assert!(ui.exists(cx, "dialog"));
    ui.with(cx, |window, cx| {
        use gpui_kit::test::TestWindowExt as _;
        window.click_at(part("dialog", "backdrop"), point(px(5.), px(5.)), cx);
    });
    ui.frame(cx);
    assert!(!ui.exists(cx, "dialog"));
    // The backdrop kept the press from the button under it.
    assert_eq!(ui.read(cx, |s| s.behind), 0);
}

#[gpui_kit::test]
fn an_exception_ignores_the_backdrop(cx: &mut TestAppContext) {
    let ui = opened(cx, Dialogs { ignore_backdrop: true, ..Dialogs::default() });
    ui.with(cx, |window, cx| {
        use gpui_kit::test::TestWindowExt as _;
        window.click_at(part("dialog", "backdrop"), point(px(5.), px(5.)), cx);
    });
    ui.frame(cx);
    assert!(ui.exists(cx, "dialog"));
    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "dialog"));
}

#[gpui_kit::test]
fn escape_leaves_a_text_input_and_a_form_select_alone(cx: &mut TestAppContext) {
    let ui = opened(cx, Dialogs::default());
    ui.click(cx, "name");
    ui.press(cx, "escape");
    assert!(ui.exists(cx, "dialog"));

    // An open list takes the first press, the select keeps the next.
    ui.click(cx, "choice");
    assert!(ui.find_part(cx, "choice", "listbox").is_some());
    ui.press(cx, "escape");
    assert!(ui.find_part(cx, "choice", "listbox").is_none());
    ui.press(cx, "escape");
    assert!(ui.exists(cx, "dialog"));

    // A press on the panel's title row gives the panel the focus.
    ui.with(cx, |window, cx| {
        use gpui_kit::test::TestWindowExt as _;
        window.click_at("dialog", point(px(40.), px(20.)), cx);
    });
    ui.frame(cx);
    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "dialog"));
}

#[gpui_kit::test]
fn a_modal_may_close_on_escape_from_its_input(cx: &mut TestAppContext) {
    let ui = opened(cx, Dialogs { escape_from_input: true, ..Dialogs::default() });
    ui.click(cx, "name");
    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "dialog"));
}

#[gpui_kit::test]
fn escape_closes_one_modal_at_a_time(cx: &mut TestAppContext) {
    let ui = opened(cx, Dialogs::default());
    ui.click(cx, "more");
    assert!(ui.exists(cx, "nested"));
    assert!(ui.focused(cx, "nested"));
    ui.press(cx, "tab");
    assert!(ui.focused(cx, "nested-ok"));
    ui.press(cx, "tab");
    assert!(ui.focused(cx, "nested-ok"));

    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "nested"));
    assert!(ui.exists(cx, "dialog"));
    assert!(ui.focused(cx, "more"));
    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "dialog"));
}

#[gpui_kit::test]
fn a_focused_control_that_goes_away_leaves_the_keys_in_the_modal(cx: &mut TestAppContext) {
    let ui = opened(cx, Dialogs::default());
    ui.click(cx, "more");
    ui.click(cx, "nested-ok");
    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "dialog"));
}

#[gpui_kit::test]
fn the_width_is_the_tier_within_the_window(cx: &mut TestAppContext) {
    let ui = opened(cx, Dialogs::default());
    assert_eq!(ui.find(cx, "dialog").bounds().size.width, px(440.));
    let bounds = ui.find(cx, "dialog").bounds();
    assert!((bounds.center().x - px(400.)).abs() <= px(1.), "{bounds:?}");

    init(cx);
    let wide = open_sized(cx, (1000., 700.), Dialogs { wide: true, ..Dialogs::default() }, dialogs);
    wide.click(cx, "opener");
    assert_eq!(wide.find(cx, "dialog").bounds().size.width, px(950.));
}

#[derive(Default)]
struct Rows {
    removed: bool,
    closed: bool,
    close: Option<gpui_kit::FocusHandle>,
}

fn rows(state: &mut Rows, _: &mut Window, cx: &mut Context<Host<Rows>>) -> gpui_kit::AnyElement {
    let close = state.close.get_or_insert_with(|| cx.focus_handle()).clone();
    let host = cx.entity();
    let other = cx.entity();
    let modal = (!state.closed).then(|| {
        Modal::new("rows", "Rows")
            .initial_focus(&close)
            .on_close(move |_, cx| {
                other.update(cx, |host, cx| {
                    host.state.closed = true;
                    cx.notify();
                })
            })
            .child(Button::new("keep", "Keep").track_focus(&close))
            .children((!state.removed).then(|| {
                Button::new("remove", "Remove").on_click(move |_, _, cx| {
                    host.update(cx, |host, cx| {
                        host.state.removed = true;
                        cx.notify();
                    })
                })
            }))
    });
    div().size_full().children(modal).into_any_element()
}

#[gpui_kit::test]
fn a_focused_row_that_is_removed_leaves_the_keys_in_the_modal(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Rows::default(), rows);
    assert!(ui.focused(cx, "keep"), "the initial focus");
    ui.click(cx, "remove");
    assert!(!ui.exists(cx, "remove"));
    assert!(ui.focused(cx, "rows"));
    ui.press(cx, "escape");
    assert!(ui.read(cx, |s| s.closed));
}

#[gpui_kit::test]
fn a_list_and_a_tooltip_draw_over_the_modal(cx: &mut TestAppContext) {
    let ui = opened(cx, Dialogs::default());
    ui.hover(cx, "choice-tip");
    ui.advance(cx, std::time::Duration::from_millis(300));
    assert!(ui.find_part(cx, "choice-tip", "bubble").is_some());

    ui.click(cx, "choice");
    // The list reaches outside the panel (on the side with more room);
    // picking there does not close the modal through the backdrop.
    let panel = ui.find(cx, "dialog").bounds();
    let option =
        |cx: &mut TestAppContext, name| ui.find_part(cx, "choice", name).expect("the list is open").bounds();
    let (first, last) = (option(cx, "option-0"), option(cx, "option-9"));
    assert!(first.top() < panel.top() || last.bottom() > panel.bottom(), "{first:?} {last:?} {panel:?}");
    let outside = if last.bottom() > panel.bottom() { "option-9" } else { "option-0" };
    let chosen = if outside == "option-9" { "j" } else { "a" };
    ui.click_part(cx, "choice", outside);
    assert!(ui.exists(cx, "dialog"));
    assert_eq!(ui.read(cx, |s| s.choice.clone()), chosen);
}
