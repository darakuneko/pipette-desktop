// SPDX-License-Identifier: GPL-2.0-or-later
//! The picker's tab reorder mode in headless windows: what opens and ends it,
//! and what its owner is told.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crate::common::{Fixture, init, open_sized};
use crate::picker_support::editor_props;
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, Context, Entity, InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, TestAppContext, Window, div, point, px,
};
use pipette_ui::components::Modal;
use pipette_ui::metrics::MODAL_SM;
use pipette_ui::picker::{Picker, PickerEvent};

/// The picker, a dialog that can cover it, and what the picker reported.
#[derive(Default)]
struct Held {
    picker: Option<Entity<Picker>>,
    built: bool,
    modal: bool,
    events: Rc<RefCell<Vec<PickerEvent>>>,
}

fn draw(
    state: &mut Held,
    window: &mut Window,
    cx: &mut Context<crate::common::Host<Held>>,
) -> gpui_kit::AnyElement {
    if !state.built {
        state.built = true;
        let mut props = editor_props();
        props.keyboard_tab = Some(cx.new(|_| gpui_kit::EmptyView).into());
        let picker = cx.new(|cx| Picker::new("picker", props, window, cx));
        let events = state.events.clone();
        cx.subscribe(&picker, move |_, _, event: &PickerEvent, _| events.borrow_mut().push(event.clone()))
            .detach();
        let events = state.events.clone();
        Picker::report_release(&picker, cx, move |event, _| events.borrow_mut().push(event));
        state.picker = Some(picker);
    }
    div()
        .w(px(1224.))
        .h(px(640.))
        .flex()
        .flex_col()
        .children(state.picker.clone())
        .children(state.modal.then(|| Modal::new("dialog", "Dialog").width(MODAL_SM).child("body")))
        .into_any_element()
}

type Ui = Fixture<Held>;

fn open(cx: &mut TestAppContext) -> Ui {
    init(cx);
    let ui = open_sized(cx, (1224., 640.), Held::default(), draw);
    ui.frame(cx);
    ui
}

/// The mode changes and tab switches reported since the last call.
fn modes(cx: &mut TestAppContext, ui: &Ui) -> Vec<PickerEvent> {
    ui.read(cx, |state| {
        state
            .events
            .borrow_mut()
            .drain(..)
            .filter(|event| {
                matches!(event, PickerEvent::ReorderModeChanged(_) | PickerEvent::KeyboardTabShown(_))
            })
            .collect()
    })
}

fn reordering(cx: &mut TestAppContext, ui: &Ui) -> bool {
    let picker = ui.read(cx, |state| state.picker.clone().expect("the picker"));
    ui.with(cx, |_, cx| picker.read(cx).reordering())
}

fn center(cx: &mut TestAppContext, ui: &Ui, id: &'static str) -> Point<Pixels> {
    ui.find(cx, id).bounds().center()
}

fn event(cx: &mut TestAppContext, ui: &Ui, input: impl InputEvent) {
    ui.with(cx, |window, cx| {
        window.dispatch_event(input.to_platform_input(), cx);
        window.render_frame(cx);
    });
}

fn down(cx: &mut TestAppContext, ui: &Ui, position: Point<Pixels>) {
    let modifiers = Modifiers::default();
    event(cx, ui, MouseMoveEvent { position, pressed_button: None, modifiers });
    let button = MouseButton::Left;
    event(cx, ui, MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false });
}

fn up(cx: &mut TestAppContext, ui: &Ui, position: Point<Pixels>) {
    let button = MouseButton::Left;
    event(cx, ui, MouseUpEvent { button, position, modifiers: Modifiers::default(), click_count: 1 });
}

#[gpui_kit::test]
fn a_click_on_a_tab_never_opens_the_mode(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.click(cx, "picker-tab-layers");
    ui.advance(cx, Duration::from_millis(700));
    assert!(!reordering(cx, &ui));
    assert_eq!(modes(cx, &ui), []);
}

#[gpui_kit::test]
fn a_press_released_elsewhere_never_opens_the_mode(cx: &mut TestAppContext) {
    let ui = open(cx);
    let at = center(cx, &ui, "picker-tab-layers");
    down(cx, &ui, at);
    up(cx, &ui, at + point(px(0.), px(300.)));
    ui.advance(cx, Duration::from_millis(700));
    assert!(!reordering(cx, &ui));
}

#[gpui_kit::test]
fn a_long_press_opens_the_mode_and_the_owner_hears_both_ends(cx: &mut TestAppContext) {
    let ui = open(cx);
    let at = center(cx, &ui, "picker-tab-layers");
    down(cx, &ui, at);
    ui.advance(cx, Duration::from_millis(500));
    up(cx, &ui, at);
    ui.frame(cx);
    assert!(reordering(cx, &ui));
    assert_eq!(modes(cx, &ui), [PickerEvent::ReorderModeChanged(true)]);
    ui.press(cx, "escape");
    assert!(!reordering(cx, &ui));
    assert_eq!(modes(cx, &ui), [PickerEvent::ReorderModeChanged(false)]);
}

/// Opens the mode from the tab `tab`.
fn reorder(cx: &mut TestAppContext, ui: &Ui, tab: &'static str) {
    ui.click(cx, tab);
    ui.press(cx, "shift-f10");
    assert!(reordering(cx, ui));
}

#[gpui_kit::test]
fn a_picker_that_is_no_longer_reorderable_ends_the_mode(cx: &mut TestAppContext) {
    let ui = open(cx);
    reorder(cx, &ui, "picker-tab-layers");
    modes(cx, &ui);
    let picker = ui.read(cx, |state| state.picker.clone().expect("the picker"));
    ui.with(cx, |_, cx| {
        picker.update(cx, |picker, cx| {
            let mut props = picker.props().clone();
            props.reorderable = false;
            picker.set_props(props, cx);
        });
    });
    assert_eq!(modes(cx, &ui), [PickerEvent::ReorderModeChanged(false)]);
}

#[gpui_kit::test]
fn a_dialog_over_the_tab_bar_ends_the_mode(cx: &mut TestAppContext) {
    let ui = open(cx);
    reorder(cx, &ui, "picker-tab-layers");
    modes(cx, &ui);
    ui.host.update(cx, |host, cx| {
        host.state.modal = true;
        cx.notify();
    });
    ui.frame(cx);
    ui.frame(cx);
    assert!(!reordering(cx, &ui));
    assert_eq!(modes(cx, &ui), [PickerEvent::ReorderModeChanged(false)]);
}

/// Releases the picker as its owner does.
fn drop_picker(cx: &mut TestAppContext, ui: &Ui) {
    ui.host.update(cx, |host, cx| {
        host.state.picker = None;
        cx.notify();
    });
    ui.frame(cx);
    ui.frame(cx);
    cx.update(|_: &mut App| {});
}

#[gpui_kit::test]
fn a_released_picker_reports_what_was_open(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.click(cx, "picker-tab-keyboard");
    reorder(cx, &ui, "picker-tab-keyboard");
    modes(cx, &ui);
    drop_picker(cx, &ui);
    assert_eq!(
        modes(cx, &ui),
        [PickerEvent::ReorderModeChanged(false), PickerEvent::KeyboardTabShown(false)]
    );
}

#[gpui_kit::test]
fn a_released_picker_with_nothing_open_reports_nothing(cx: &mut TestAppContext) {
    let ui = open(cx);
    drop_picker(cx, &ui);
    assert_eq!(modes(cx, &ui), []);
}
