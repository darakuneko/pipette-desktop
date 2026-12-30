// SPDX-License-Identifier: GPL-2.0-or-later
//! The tooltip: its delay, where it goes and when it closes.

mod common;

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{Context, Role, TestAppContext, Window, div, point, px};

use common::{Fixture, Host, init, open};
use pipette_ui::components::{Button, Side, Tooltip};

struct Triggers {
    disabled: bool,
}

fn triggers(state: &mut Triggers, _: &mut Window, _: &mut Context<Host<Triggers>>) -> gpui_kit::AnyElement {
    let at = |left: f32, top: f32| div().absolute().left(px(left)).top(px(top));
    div()
        .size_full()
        .relative()
        .child(at(300., 300.).child(
            Tooltip::new("middle", "Undo", Button::new("middle-button", "Undo")).disabled(state.disabled),
        ))
        .child(at(0., 0.).child(Tooltip::new(
            "corner",
            "A long text that is wider than its trigger",
            Button::new("corner-button", "C"),
        )))
        .child(at(770., 570.).child(
            Tooltip::new("edge", "Right of the edge", Button::new("edge-button", "E")).side(Side::Right),
        ))
        .child(at(100., 500.).child(Tooltip::new("wide", "word ".repeat(200), "hover me")))
        .into_any_element()
}

const DELAY: Duration = Duration::from_millis(300);

fn bubble(
    ui: &Fixture<Triggers>,
    cx: &mut TestAppContext,
    id: &'static str,
) -> Option<gpui_kit::Bounds<gpui_kit::Pixels>> {
    ui.find_part(cx, id, "bubble").map(|bubble| bubble.bounds())
}

#[gpui_kit::test]
fn the_bubble_opens_after_the_delay_and_closes_at_once(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Triggers { disabled: false }, triggers);
    ui.hover(cx, "middle");
    ui.advance(cx, DELAY - Duration::from_millis(1));
    assert!(bubble(&ui, cx, "middle").is_none());
    ui.advance(cx, Duration::from_millis(1));
    let shown = ui.find_part(cx, "middle", "bubble").expect("the bubble is open");
    assert_eq!((shown.role(), shown.label()), (Some(Role::Tooltip), Some("Undo")));

    // Above the trigger, centred, 8px away.
    let trigger = ui.find(cx, "middle-button").bounds();
    let shown = shown.bounds();
    assert_eq!(trigger.top() - shown.bottom(), px(8.));
    assert!((shown.center().x - trigger.center().x).abs() <= px(0.5));

    ui.hover(cx, "corner");
    assert!(bubble(&ui, cx, "middle").is_none());
}

#[gpui_kit::test]
fn a_hover_shorter_than_the_delay_shows_nothing(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Triggers { disabled: false }, triggers);
    ui.hover(cx, "middle");
    ui.advance(cx, Duration::from_millis(200));
    ui.hover(cx, "wide");
    ui.hover(cx, "middle");
    ui.advance(cx, Duration::from_millis(200));
    assert!(bubble(&ui, cx, "middle").is_none());
}

#[gpui_kit::test]
fn the_bubble_stays_inside_the_window(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Triggers { disabled: false }, triggers);
    ui.hover(cx, "corner");
    ui.advance(cx, DELAY);
    let corner = bubble(&ui, cx, "corner").expect("open");
    assert_eq!(corner.origin, point(px(8.), px(8.)));

    ui.hover(cx, "edge");
    ui.advance(cx, DELAY);
    let edge = bubble(&ui, cx, "edge").expect("open");
    assert_eq!((edge.right(), edge.bottom()), (px(792.), px(592.)));

    ui.hover(cx, "wide");
    ui.advance(cx, DELAY);
    let wide = bubble(&ui, cx, "wide").expect("open");
    assert!(wide.size.width <= px(384.), "{wide:?}");
    assert!(wide.size.height > px(40.), "the text wraps: {wide:?}");
}

#[gpui_kit::test]
fn focus_opens_the_tooltip_and_leaving_closes_it(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Triggers { disabled: false }, triggers);
    ui.press(cx, "tab");
    assert!(ui.focused(cx, "middle-button"));
    ui.advance(cx, DELAY);
    assert!(bubble(&ui, cx, "middle").is_some());
    ui.press(cx, "tab");
    assert!(ui.focused(cx, "corner-button"));
    assert!(bubble(&ui, cx, "middle").is_none());
    ui.advance(cx, DELAY);
    assert!(bubble(&ui, cx, "corner").is_some());
}

#[gpui_kit::test]
fn a_disabled_tooltip_stays_closed(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Triggers { disabled: true }, triggers);
    ui.hover(cx, "middle");
    ui.advance(cx, DELAY * 2);
    assert!(bubble(&ui, cx, "middle").is_none());
    ui.press(cx, "tab");
    ui.advance(cx, DELAY * 2);
    assert!(bubble(&ui, cx, "middle").is_none());
}
