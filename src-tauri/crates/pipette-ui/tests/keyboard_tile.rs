// SPDX-License-Identifier: GPL-2.0-or-later
//! The keycode tile of the pickers.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::{Fixture, Host, init, open, part};
use gpui_kit::prelude::*;
use gpui_kit::test::{ClickOptions, TestWindowExt as _};
use gpui_kit::{Context, ElementId, Modifiers, Role, TestAppContext, Window, div, px};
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
    assert!(hovered.contains(&("a".into(), TileEvent::HoverEnd)), "{hovered:?}");
    let start = TileEvent::HoverStart { half: Some(TileHalf::Base), bounds };
    assert!(hovered.contains(&("split".into(), start)), "{hovered:?}");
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
