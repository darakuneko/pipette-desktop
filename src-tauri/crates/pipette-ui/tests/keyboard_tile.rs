// SPDX-License-Identifier: GPL-2.0-or-later
//! The keycode tile of the pickers.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::{Fixture, Host, init, open, part};
use gpui_kit::prelude::*;
use gpui_kit::test::{ClickOptions, TestWindowExt as _};
use gpui_kit::{
    Context, ElementId, InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Role, TestAppContext, Window, div, px,
};
use pipette_ui::keyboard::{ClickModifiers, KeycodeTile, TileEvent, TileHalf, TileHandler, TileState};

#[derive(Default)]
struct Tiles {
    events: Rc<RefCell<Vec<(ElementId, TileEvent)>>>,
}

fn draw(state: &mut Tiles, _: &mut Window, _: &mut Context<Host<Tiles>>) -> gpui_kit::AnyElement {
    let events = state.events.clone();
    let handler: TileHandler =
        Rc::new(move |id, event, _, _| events.borrow_mut().push((id.clone(), event.clone())));
    let selected = TileState { selected: true, ..TileState::default() };
    div()
        .flex()
        .gap(px(4.))
        .p(px(20.))
        .child(KeycodeTile::new("a", "A").on_event(handler.clone()))
        .child(KeycodeTile::new("quad", "1\n2\n3\n4").state(selected).on_event(handler.clone()))
        .child(KeycodeTile::split("split", "!", "1").on_event(handler))
        .into_any_element()
}

fn events(ui: &Fixture<Tiles>, cx: &mut TestAppContext) -> Vec<(ElementId, TileEvent)> {
    ui.read(cx, |state| state.events.borrow_mut().drain(..).collect())
}

fn clicks(events: Vec<(ElementId, TileEvent)>) -> Vec<(ElementId, TileEvent)> {
    events
        .into_iter()
        .filter(|(_, event)| matches!(event, TileEvent::Click { .. } | TileEvent::DoubleClick { .. }))
        .collect()
}

fn click(half: Option<TileHalf>) -> TileEvent {
    TileEvent::Click { half, modifiers: ClickModifiers::default() }
}

#[gpui_kit::test]
fn tiles_report_clicks_with_their_id_and_half(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Tiles::default(), draw);
    let tile = ui.find(cx, "a");
    assert_eq!((tile.role(), tile.label()), (Some(Role::Button), Some("A")));
    assert_eq!(tile.bounds().size, gpui_kit::size(px(44.), px(44.)));
    assert_eq!(ui.find(cx, "quad").label(), Some("1 2 3 4"));

    ui.click(cx, "a");
    assert_eq!(clicks(events(&ui, cx)), [("a".into(), click(None))]);
    for (name, half) in [("shifted", TileHalf::Shifted), ("base", TileHalf::Base)] {
        ui.click_part(cx, "split", name);
        assert_eq!(clicks(events(&ui, cx)), [("split".into(), click(Some(half)))]);
    }

    let options = ClickOptions::new().with_modifiers(Modifiers::shift());
    ui.with(cx, |window, cx| window.click_with_options("a", options, cx));
    let shift = TileEvent::Click { half: None, modifiers: ClickModifiers { ctrl: false, shift: true } };
    assert_eq!(clicks(events(&ui, cx)), [("a".into(), shift)]);

    ui.with(cx, |window, cx| window.double_click("a", cx));
    let done = clicks(events(&ui, cx));
    assert_eq!(done.len(), 3, "{done:?}");
    assert_eq!(done[2].1, TileEvent::DoubleClick { half: None });
}

#[gpui_kit::test]
fn hover_reports_the_bounds_of_the_tile_or_half(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Tiles::default(), draw);
    ui.hover(cx, "a");
    let bounds = ui.find(cx, "a").bounds();
    let start = TileEvent::HoverStart { half: None, bounds };
    assert_eq!(events(&ui, cx), [("a".into(), start)]);
    ui.with(cx, |window, cx| window.hover(part("split", "base"), cx));
    ui.frame(cx);
    let bounds = ui.with(cx, |window, _| window.find(part("split", "base")).bounds());
    let hovered = events(&ui, cx);
    let start = TileEvent::HoverStart { half: Some(TileHalf::Base), bounds };
    let ended = TileEvent::HoverEnd { half: None };
    assert_eq!(hovered, [("a".into(), ended), ("split".into(), start)]);
}

#[gpui_kit::test]
fn a_tile_is_a_button_for_the_keyboard(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Tiles::default(), draw);
    ui.press(cx, "tab");
    ui.press(cx, "enter");
    assert_eq!(clicks(events(&ui, cx)), [("a".into(), click(None))]);
    ui.press(cx, "tab");
    ui.press(cx, "tab");
    ui.press(cx, "space");
    assert_eq!(clicks(events(&ui, cx)), [("split".into(), click(Some(TileHalf::Shifted)))]);
}

#[gpui_kit::test]
fn a_split_tile_ends_each_half_before_the_next(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Tiles::default(), draw);
    let mut seen = Vec::new();
    for name in ["shifted", "base", "shifted"] {
        ui.with(cx, |window, cx| window.hover(part("split", name), cx));
        ui.frame(cx);
        for (id, event) in events(&ui, cx) {
            assert_eq!(id, ElementId::from("split"));
            seen.push(match event {
                TileEvent::HoverStart { half, .. } => ("start", half),
                TileEvent::HoverEnd { half } => ("end", half),
                other => panic!("{other:?}"),
            });
        }
    }
    let (top, bottom) = (Some(TileHalf::Shifted), Some(TileHalf::Base));
    let expected = [("start", top), ("end", top), ("start", bottom), ("end", bottom), ("start", top)];
    assert_eq!(seen, expected);
}

#[gpui_kit::test]
fn a_tile_double_click_needs_both_clicks_on_the_same_half(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Tiles::default(), draw);
    let at = |cx: &mut TestAppContext, name| {
        ui.with(cx, |window, _| window.find(part("split", name)).bounds().center())
    };
    let click = |cx: &mut TestAppContext, position, count| {
        let modifiers = Modifiers::default();
        let button = MouseButton::Left;
        ui.with(cx, |window, cx| {
            let moved = MouseMoveEvent { position, pressed_button: None, modifiers };
            window.dispatch_event(moved.to_platform_input(), cx);
            window.render_frame(cx);
            let down = MouseDownEvent { button, position, modifiers, click_count: count, first_mouse: false };
            window.dispatch_event(down.to_platform_input(), cx);
            let up = MouseUpEvent { button, position, modifiers, click_count: count };
            window.dispatch_event(up.to_platform_input(), cx);
        });
        ui.frame(cx);
    };
    let (top, bottom) = (at(cx, "shifted"), at(cx, "base"));
    click(cx, top, 1);
    click(cx, bottom, 2);
    let done = clicks(events(&ui, cx));
    assert!(!done.iter().any(|(_, event)| matches!(event, TileEvent::DoubleClick { .. })), "{done:?}");
    click(cx, bottom, 2);
    let done = clicks(events(&ui, cx));
    let half = Some(TileHalf::Base);
    assert_eq!(done.last().map(|(_, event)| event), Some(&TileEvent::DoubleClick { half }));
}
