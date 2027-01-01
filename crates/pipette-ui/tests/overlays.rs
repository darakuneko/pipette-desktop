// SPDX-License-Identifier: GPL-2.0-or-later
//! Lists, popovers, tooltips and the shared hover bubble: outside presses,
//! where lists open, and what takes the focus.

mod common;

use std::time::Duration;

use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyElement, App, Bounds, Context, Entity, Role, SharedString, TestAppContext, TestSupportExt as _,
    Window, div, point, px, size,
};

use common::{Fixture, Host, init, open, open_sized, part};
use pipette_ui::components::{
    Button, ChangeEntity as _, HoverBubble, Modal, Popover, Select, SelectOption, SelectOptions, TextInput,
    Tooltip, new_input_state,
};
use pipette_ui::metrics::MODAL_SM;
use pipette_ui::zoom;

#[derive(Default)]
struct S {
    modal: bool,
    popover: bool,
    popover_in_modal: bool,
    chosen: SharedString,
    rows: usize,
    top: f32,
    behind: usize,
    input: Option<Entity<InputState>>,
    bubble: Option<Entity<HoverBubble>>,
}

type Cx<'a> = Context<'a, Host<S>>;

fn set(cx: &mut Cx, change: fn(&mut S)) -> impl Fn(&mut Window, &mut App) + 'static + use<> {
    let host = cx.entity();
    move |_, cx| host.change(cx, |host, _| change(&mut host.state))
}

fn click(cx: &mut Cx, change: fn(&mut S)) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + use<> {
    let run = set(cx, change);
    move |_, window, cx| run(window, cx)
}

fn options(n: usize) -> SelectOptions {
    (0..n).map(|i| SelectOption::new(i.to_string(), format!("Option {i}"))).collect::<Vec<_>>().into()
}

fn dialog(s: &mut S, _: &mut Window, cx: &mut Cx) -> AnyElement {
    let modal = s.modal.then(|| {
        Modal::new("m", "M")
            .width(MODAL_SM)
            .on_close(set(cx, |s| s.modal = false))
            .child(Select::new("select", "S", options(3), "0"))
            .child(Button::new("anchor", "Anchor").on_click(click(cx, |s| s.popover_in_modal = true)))
    });
    let popover = |cx: &mut Cx, id: &'static str, open: bool, close: fn(&mut S)| {
        let anchor = Bounds::new(point(px(300.), px(100.)), size(px(40.), px(20.)));
        open.then(|| {
            Popover::new(id, "Keys", anchor).on_close(set(cx, close)).child(Button::new("inside", "Inside"))
        })
    };
    div()
        .size_full()
        .child(div().flex().child(Button::new("opener", "Open").on_click(click(cx, |s| s.modal = true))))
        .child(div().flex().child(Button::new("behind", "Behind").on_click(click(cx, |s| s.behind += 1))))
        .child(div().flex().child(Button::new("pop", "Pop").on_click(click(cx, |s| s.popover = true))))
        .children(popover(cx, "popover", s.popover, |s| s.popover = false))
        .children(modal)
        .children(popover(cx, "modal-popover", s.popover_in_modal, |s| s.popover_in_modal = false))
        .into_any_element()
}

fn backdrop(ui: &Fixture<S>, cx: &mut TestAppContext) {
    ui.with(cx, |window, cx| window.click_at(part("m", "backdrop"), point(px(5.), px(5.)), cx));
    ui.frame(cx);
}

#[gpui_kit::test]
fn one_press_outside_closes_the_list_and_not_the_modal(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), dialog);
    ui.click(cx, "opener");
    ui.click(cx, "select");
    assert!(ui.find_part(cx, "select", "listbox").is_some());
    backdrop(&ui, cx);
    assert!(ui.find_part(cx, "select", "listbox").is_none());
    assert!(ui.exists(cx, "m"));
    backdrop(&ui, cx);
    assert!(!ui.exists(cx, "m"));
    assert_eq!(ui.read(cx, |s| s.behind), 0);
}

#[gpui_kit::test]
fn a_popover_closes_on_outside_press_and_escape(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), dialog);
    ui.click(cx, "pop");
    let popover = ui.find(cx, "popover");
    assert_eq!((popover.role(), popover.label()), (Some(Role::Dialog), Some("Keys")));
    // Under the anchor, 4px away, left edges aligned.
    assert_eq!(popover.bounds().origin, point(px(300.), px(124.)));
    ui.click(cx, "inside");
    assert!(ui.exists(cx, "popover"));
    // As in the React popover, the press goes on to what is under it.
    ui.click(cx, "behind");
    assert!(!ui.exists(cx, "popover"));
    assert_eq!(ui.read(cx, |s| s.behind), 1);

    ui.click(cx, "pop");
    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "popover"));
}

#[gpui_kit::test]
fn over_a_modal_a_popover_takes_the_first_press_and_escape(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), dialog);
    ui.click(cx, "opener");
    ui.click(cx, "anchor");
    assert!(ui.exists(cx, "modal-popover"));
    backdrop(&ui, cx);
    assert!(!ui.exists(cx, "modal-popover"));
    assert!(ui.exists(cx, "m"), "the press did not close the modal too");

    ui.click(cx, "anchor");
    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "modal-popover"));
    assert!(ui.exists(cx, "m"));
    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "m"));
}

fn placed(s: &mut S, _: &mut Window, cx: &mut Cx) -> AnyElement {
    let host = cx.entity();
    div()
        .size_full()
        .child(div().absolute().top(px(s.top)).left(px(20.)).child(
            Select::new("select", "S", options(s.rows), s.chosen.clone()).on_change(move |value, _, cx| {
                let value = value.clone();
                host.change(cx, |host, _| host.state.chosen = value)
            }),
        ))
        .into_any_element()
}

#[gpui_kit::test]
fn a_list_fits_the_side_with_more_room_and_shows_the_chosen_option(cx: &mut TestAppContext) {
    for (percent, height, at) in [(100, 600., 0.95), (200, 400., 0.85), (150, 700., 0.45), (200, 900., 0.45)]
    {
        init(cx);
        cx.update(|cx| zoom::set_zoom_factor(percent, cx));
        let ui = open_sized(
            cx,
            (1366., height),
            S { top: height * at, rows: 50, chosen: "49".into(), ..S::default() },
            placed,
        );
        ui.click(cx, "select");
        let trigger = ui.find(cx, "select").bounds();
        let list = ui.find_part(cx, "select", "listbox").expect("open").bounds();
        let case = format!("{percent}% {height} {at}: {trigger:?} {list:?}");
        assert!(list.top() >= px(0.) && list.bottom() <= px(height), "{case}");
        assert!(list.bottom() <= trigger.top() || list.top() >= trigger.bottom(), "{case}");
        let above = trigger.top() > px(height) - trigger.bottom();
        assert_eq!(list.bottom() <= trigger.top(), above, "{case}");
        let chosen = ui.find_part(cx, "select", "option-49").expect("scrolled into view").bounds();
        assert!(chosen.top() >= list.top() && chosen.bottom() <= list.bottom(), "{case} {chosen:?}");
    }
}

#[gpui_kit::test]
fn a_long_list_builds_only_the_rows_in_view(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S { rows: 300, chosen: "0".into(), ..S::default() }, placed);
    assert!(ui.find_part(cx, "select", "option-0").is_none(), "closed");
    ui.click(cx, "select");
    assert!(ui.find_part(cx, "select", "option-0").is_some());
    assert!(ui.find_part(cx, "select", "option-299").is_none());
    ui.press(cx, "end");
    assert!(ui.find_part(cx, "select", "option-299").is_some());
    assert_eq!(ui.find_part(cx, "select", "active").expect("announced").label(), Some("Option 299"));
    ui.press(cx, "enter");
    assert_eq!(ui.read(cx, |s| s.chosen.clone()), "299");
}

fn wrappers(s: &mut S, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let input = s.input.get_or_insert_with(|| new_input_state(window, cx)).clone();
    div()
        .size_full()
        .flex()
        .gap(px(50.))
        .child(TextInput::new("name", &input, "Name"))
        .child(Tooltip::new("tip", "About", div().child("info text")))
        .into_any_element()
}

#[gpui_kit::test]
fn a_tooltip_wrapper_takes_no_focus_by_a_click(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), wrappers);
    ui.click(cx, "name");
    ui.click(cx, "tip");
    assert!(ui.focused(cx, "name"));
    assert!(!ui.focused(cx, "tip"));
    assert_eq!(ui.find(cx, "described").description(), Some("About"));
}

fn hovers(s: &mut S, _: &mut Window, cx: &mut Cx) -> AnyElement {
    let bubble = s.bubble.get_or_insert_with(|| cx.new(|_| HoverBubble::new("bubble"))).clone();
    let targets = (0..200).map(|i| {
        let bubble = bubble.clone();
        let bounds = Bounds::new(
            point(px((i % 20) as f32 * 30.), px(100. + (i / 20) as f32 * 30.)),
            size(px(30.), px(30.)),
        );
        div()
            .id(("target", i as usize))
            .test_support()
            .absolute()
            .left(bounds.left())
            .top(bounds.top())
            .size(px(30.))
            .on_hover(move |hovered, window, cx| {
                bubble.update(cx, |bubble, cx| {
                    if *hovered {
                        bubble.show(format!("Key {i}"), bounds, window, cx);
                    } else {
                        bubble.hide(cx);
                    }
                })
            })
    });
    div().size_full().relative().children(targets).child(bubble).into_any_element()
}

#[gpui_kit::test]
fn one_bubble_serves_many_targets(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), hovers);
    let hover = |ui: &Fixture<S>, cx: &mut TestAppContext, i: usize| {
        ui.with(cx, |window, cx| window.hover(("target", i), cx));
        ui.frame(cx);
    };
    let label = |ui: &Fixture<S>, cx: &mut TestAppContext| {
        ui.with(cx, |window, _| window.try_find("bubble").and_then(|b| b.label().map(str::to_owned)))
    };
    hover(&ui, cx, 25);
    ui.advance(cx, Duration::from_millis(299));
    assert_eq!(label(&ui, cx), None);
    ui.advance(cx, Duration::from_millis(1));
    assert_eq!(label(&ui, cx).as_deref(), Some("Key 25"));
    // Above the target, centred, 8px away.
    let bubble = ui.find(cx, "bubble").bounds();
    assert_eq!(bubble.bottom(), px(130. - 8.));
    hover(&ui, cx, 26);
    assert_eq!(label(&ui, cx), None);
    ui.advance(cx, Duration::from_millis(300));
    assert_eq!(label(&ui, cx).as_deref(), Some("Key 26"));
}
