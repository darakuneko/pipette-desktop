// SPDX-License-Identifier: GPL-2.0-or-later
//! Several modals: which one has the focus and Escape, what replaces what,
//! and what reaches the screen under them.

mod common;

use std::time::Duration;

use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Entity, TestAppContext, Window, div, px};

use common::{Host, init, open};
use pipette_ui::components::{
    Button, ChangeEntity as _, Modal, TextInput, Tooltip, modal_open, new_input_state,
};
use pipette_ui::metrics::{MODAL_MD, MODAL_SM};

#[derive(Default)]
struct S {
    outer: bool,
    inner: bool,
    /// Draw the inner modal inside the outer one, not beside it.
    nested: bool,
    row_gone: bool,
    a: bool,
    b: bool,
    keys: usize,
    ups: usize,
    input: Option<Entity<InputState>>,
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

fn stacked(s: &mut S, _: &mut Window, cx: &mut Cx) -> AnyElement {
    let mut inner = s.inner.then(|| {
        Modal::new("inner", "Inner")
            .width(MODAL_SM)
            .on_close(set(cx, |s| s.inner = false))
            .children(
                (!s.row_gone).then(|| Button::new("row", "Row").on_click(click(cx, |s| s.row_gone = true))),
            )
            .child(Button::new("inner-ok", "OK"))
    });
    let outer = s.outer.then(|| {
        let modal = Modal::new("outer", "Outer")
            .width(MODAL_MD)
            .on_close(set(cx, |s| s.outer = false))
            .child(Button::new("more", "More").on_click(click(cx, |s| s.inner = true)));
        if s.nested { modal.children(inner.take()) } else { modal }
    });
    div()
        .size_full()
        .child(Button::new("opener", "Open").on_click(click(cx, |s| s.outer = true)))
        .children(outer)
        .children(inner)
        .into_any_element()
}

#[gpui_kit::test]
fn the_top_modal_recovers_the_focus_and_takes_escape(cx: &mut TestAppContext) {
    for nested in [false, true] {
        init(cx);
        let ui = open(cx, S { nested, ..S::default() }, stacked);
        ui.click(cx, "opener");
        ui.click(cx, "more");
        assert!(ui.focused(cx, "inner"), "nested {nested}");
        ui.click(cx, "row");
        assert!(ui.focused(cx, "inner"), "nested {nested}: after its row went");
        ui.press(cx, "escape");
        assert!(!ui.exists(cx, "inner"), "nested {nested}");
        assert!(ui.exists(cx, "outer"), "nested {nested}");
        assert!(ui.focused(cx, "more"), "nested {nested}");
        ui.press(cx, "escape");
        assert!(!ui.exists(cx, "outer"));
        assert!(ui.focused(cx, "opener"));
    }
}

fn swap(s: &mut S, _: &mut Window, cx: &mut Cx) -> AnyElement {
    let first = s.a.then(|| {
        Modal::new("a", "A")
            .on_close(set(cx, |s| s.a = false))
            .child(Button::new("next", "Next").on_click(click(cx, |s| (s.a, s.b) = (false, true))))
    });
    let second = s.b.then(|| Modal::new("b", "B").on_close(set(cx, |s| s.b = false)).child("text"));
    div()
        .size_full()
        .child(Button::new("opener", "Open").on_click(click(cx, |s| s.a = true)))
        .children(first)
        .children(second)
        .into_any_element()
}

#[gpui_kit::test]
fn a_replacing_modal_inherits_the_saved_focus(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), swap);
    ui.click(cx, "opener");
    ui.click(cx, "next");
    assert!(ui.focused(cx, "b"));
    assert!(ui.with(cx, |window, cx| modal_open(window, cx)));
    ui.press(cx, "escape");
    assert!(!ui.exists(cx, "b"));
    assert!(ui.focused(cx, "opener"));
    assert!(!ui.with(cx, |window, cx| modal_open(window, cx)));
}

fn screen(s: &mut S, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let input = s.input.get_or_insert_with(|| new_input_state(window, cx)).clone();
    let (down, up) = (cx.entity(), cx.entity());
    let modal = s.a.then(|| {
        Modal::new("m", "M")
            .width(MODAL_SM)
            .on_close(set(cx, |s| s.a = false))
            .child(TextInput::new("name", &input, "Name"))
            .child(Button::new("ok", "OK").on_click(click(cx, |s| s.row_gone = true)))
    });
    div()
        .id("screen")
        .size_full()
        .on_key_down(move |_, window, cx| {
            // A key typed into an input of the modal is marked handled.
            if !window.default_prevented() {
                down.change(cx, |host, _| host.state.keys += 1);
            }
        })
        .on_key_up(move |_, _, cx| up.change(cx, |host, _| host.state.ups += 1))
        .child(Tooltip::new(
            "tip",
            "open it",
            Button::new("opener", "Open").on_click(click(cx, |s| s.a = true)),
        ))
        .children(modal)
        .into_any_element()
}

#[gpui_kit::test]
fn keys_stay_in_the_modal_and_typing_still_works(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), screen);
    ui.click(cx, "opener");
    ui.press(cx, "secondary-z");
    ui.press(cx, "a");
    ui.press(cx, "enter");
    assert_eq!(ui.read(cx, |s| (s.keys, s.ups)), (0, 0));

    ui.click(cx, "name");
    ui.with(cx, |window, cx| gpui_kit::test::TestWindowExt::input(window, "abc", cx));
    ui.press(cx, "secondary-a");
    assert_eq!(ui.find(cx, "name").value(), Some("abc"));
    // A character asked for with Control and Alt held (AltGr) is typed.
    ui.press(cx, "end");
    ui.with(cx, |window, cx| {
        let mut key = gpui_kit::Keystroke::parse("ctrl-alt-q").expect("a key");
        key.key_char = Some("@".into());
        let event =
            gpui_kit::KeyDownEvent { keystroke: key.clone(), is_held: false, prefer_character_input: true };
        let result = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(event), cx);
        assert!(result.propagate, "left for the platform to type");
    });
    assert_eq!(ui.read(cx, |s| (s.keys, s.ups)), (0, 0));

    // Enter and Space still press a focused button of the modal.
    ui.press(cx, "tab");
    ui.press(cx, "enter");
    assert!(ui.read(cx, |s| s.row_gone));
}

#[gpui_kit::test]
fn a_tooltip_under_a_modal_closes_as_it_opens(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), screen);
    assert_eq!(ui.find(cx, "opener").description(), Some("open it"));
    ui.hover(cx, "tip");
    ui.advance(cx, Duration::from_millis(400));
    assert!(ui.find_part(cx, "tip", "bubble").is_some());
    ui.click(cx, "opener");
    assert!(ui.find_part(cx, "tip", "bubble").is_none());
    ui.advance(cx, Duration::from_millis(400));
    assert!(ui.find_part(cx, "tip", "bubble").is_none());
}

fn ime(s: &mut S, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let input = s.input.get_or_insert_with(|| new_input_state(window, cx)).clone();
    let mut modal =
        Modal::new("m", "M").on_close(set(cx, |s| s.a = false)).child(TextInput::new("name", &input, "Name"));
    // `nested` stands for "closes from its input" here.
    if s.nested {
        modal = modal.escape_from_input();
    }
    div().size_full().h(px(400.)).children(s.a.then_some(modal)).into_any_element()
}

#[gpui_kit::test]
fn escape_never_closes_while_an_ime_is_composing(cx: &mut TestAppContext) {
    use gpui_kit::EntityInputHandler as _;
    for escape_from_input in [false, true] {
        init(cx);
        let ui = open(cx, S { a: true, nested: escape_from_input, ..S::default() }, ime);
        ui.click(cx, "name");
        let input = ui.read(cx, |s| s.input.clone()).expect("made while drawing");
        ui.with(cx, |window, cx| {
            input.update(cx, |input, cx| input.replace_and_mark_text_in_range(None, "に", None, window, cx))
        });
        ui.press(cx, "escape");
        assert!(ui.exists(cx, "m"), "escape_from_input {escape_from_input}");
        // With the composition over, the next press does what it does.
        ui.press(cx, "escape");
        assert_eq!(ui.exists(cx, "m"), !escape_from_input);
    }
}
