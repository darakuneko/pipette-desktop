// SPDX-License-Identifier: GPL-2.0-or-later
//! The checkbox, the number input, the slider, the textarea, the setting
//! rows, the disclosure row and the row list; and how controls behave when
//! disabled, pressed or drawn by the hundred.

use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::component::input::TextareaState;
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyElement, App, Context, Entity, InputEvent as _, Modifiers, MouseMoveEvent, Render, Role, SharedString,
    StyleRefinement, TestAppContext, Window, div, point, px, size,
};

use crate::common::{Host, init, open};
use pipette_ui::assets::IconName;
use pipette_ui::components::{
    Button, ButtonVariant, ChangeEntity as _, Checkbox, ConfirmButton, DisclosureRow, Icon, IconButton,
    ListRow, NumberEvent, NumberInput, NumberState, RowList, Select, SelectOption, Slider, SliderEvent,
    SliderState, TextArea, ToggleRow, new_number_state, new_slider_state, new_textarea_state,
};
use pipette_ui::metrics::space;

#[derive(Default)]
struct S {
    checked: bool,
    on: bool,
    open: bool,
    disabled: bool,
    presses: usize,
    number: Option<Entity<NumberState>>,
    commits: Vec<i64>,
    slider: Option<Entity<SliderState>>,
    values: Vec<f32>,
    text: Option<Entity<TextareaState>>,
    spin: bool,
}

type Cx<'a> = Context<'a, Host<S>>;

fn set<A: 'static>(cx: &mut Cx, change: fn(&mut S, A)) -> impl Fn(A, &mut Window, &mut App) + use<A> {
    let host = cx.entity();
    move |value, _, cx| host.change(cx, |host, _| change(&mut host.state, value))
}

fn form(s: &mut S, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let number = match &s.number {
        Some(number) => number.clone(),
        None => {
            let number = new_number_state(window, cx, 100, 50..=200);
            cx.subscribe(&number, |host, _, event: &NumberEvent, cx| {
                if let NumberEvent::Commit(value) = event {
                    host.state.commits.push(*value);
                    cx.notify();
                }
            })
            .detach();
            s.number = Some(number.clone());
            number
        }
    };
    let slider = match &s.slider {
        Some(slider) => slider.clone(),
        None => {
            let slider = new_slider_state(cx, 10., 0., 255.);
            cx.subscribe(&slider, |host, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    host.state.values.push(value.end());
                    cx.notify();
                }
            })
            .detach();
            s.slider = Some(slider.clone());
            slider
        }
    };
    let text = s.text.get_or_insert_with(|| new_textarea_state(window, cx, 4)).clone();
    let toggle = set(cx, |s, on| s.on = on);
    let disclose = cx.entity();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w(px(400.))
        .child(Checkbox::new("check", "Shift", s.checked).on_change(set(cx, |s, on| s.checked = on)))
        .child(NumberInput::new("number", &number, "Zoom"))
        .child(div().flex().child(Slider::new("slider", &slider, "Brightness")))
        .child(TextArea::new("text", &text, "Macro").placeholder("JSON"))
        .child(
            ToggleRow::new("row", "Launch at Login", s.on)
                .description("Start Pipette when you sign in")
                .on_change(move |on, window, cx| toggle(on, window, cx)),
        )
        .child(
            DisclosureRow::new("group", "Group (3)", s.open)
                .on_toggle(move |_, cx| disclose.change(cx, |host, _| host.state.open = !host.state.open)),
        )
        .into_any_element()
}

#[gpui_kit::test]
fn a_checkbox_toggles_by_its_label_and_by_space(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), form);
    let check = ui.find(cx, "check");
    assert_eq!(
        (check.role(), check.label(), check.checked()),
        (Some(Role::CheckBox), Some("Shift"), Some(false))
    );
    ui.click(cx, "check");
    assert!(ui.read(cx, |s| s.checked));
    ui.press(cx, "space");
    assert!(!ui.read(cx, |s| s.checked));
    ui.press(cx, "enter");
    assert!(!ui.read(cx, |s| s.checked), "a native checkbox ignores Enter");
}

#[gpui_kit::test]
fn a_number_input_takes_a_value_in_its_range(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), form);
    // GPUI reports a blur only in an active window.
    ui.with(cx, |window, _| window.activate_window());
    ui.frame(cx);
    let number = ui.find(cx, "number");
    assert_eq!(
        (number.role(), number.label(), number.value()),
        (Some(Role::SpinButton), Some("Zoom"), Some("100"))
    );
    ui.click(cx, "number");
    ui.press(cx, "secondary-a");
    ui.with(cx, |window, cx| window.input("999", cx));
    assert!(ui.read(cx, |s| s.commits.is_empty()), "not while typing");
    ui.press(cx, "enter");
    assert_eq!(ui.read(cx, |s| s.commits.clone()), [200]);
    ui.press(cx, "down");
    ui.press(cx, "down");
    assert_eq!(ui.read(cx, |s| s.commits.clone()), [200, 199, 198]);
    assert_eq!(ui.find(cx, "number").value(), Some("198"));
    ui.click_part(cx, "number", "up");
    assert_eq!(ui.find(cx, "number").value(), Some("199"));

    // Leaving the field takes what was typed; what is no number is dropped.
    ui.click(cx, "number");
    ui.press(cx, "secondary-a");
    ui.with(cx, |window, cx| window.input("abc", cx));
    ui.press(cx, "tab");
    assert_eq!(ui.find(cx, "number").value(), Some("199"));
}

#[gpui_kit::test]
fn a_slider_moves_by_the_pointer(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), form);
    assert!(ui.exists(cx, "slider"));
    ui.click(cx, "slider");
    let value = ui.read(cx, |s| *s.values.last().expect("a change"));
    assert!((value - 127.).abs() <= 2., "the middle: {value}");
}

#[gpui_kit::test]
fn a_textarea_takes_lines_and_a_row_and_a_group_toggle(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), form);
    ui.click(cx, "text");
    ui.with(cx, |window, cx| window.input("a", cx));
    ui.press(cx, "enter");
    ui.with(cx, |window, cx| window.input("b", cx));
    let text = ui.read(cx, |s| s.text.clone()).expect("made while drawing");
    assert_eq!(cx.update(|cx| text.read(cx).value()), "a\nb");

    let switch = ui.find_part(cx, "row", "toggle").expect("the row's switch");
    assert_eq!((switch.role(), switch.label()), (Some(Role::Switch), Some("Launch at Login")));
    ui.click_part(cx, "row", "toggle");
    assert!(ui.read(cx, |s| s.on));

    assert_eq!(ui.find(cx, "group").expanded(), Some(false));
    ui.click(cx, "group");
    assert_eq!(ui.find(cx, "group").expanded(), Some(true));
}

fn list(_: &mut S, _: &mut Window, _: &mut Cx) -> AnyElement {
    div()
        .h(px(300.))
        .flex()
        .flex_col()
        .child(RowList::new("list", "Packs", 500, space(10.), |i, _, _| {
            ListRow::new().active(i == 0).child(format!("Pack {i}")).into_any_element()
        }))
        .into_any_element()
}

#[gpui_kit::test]
fn a_row_list_builds_only_the_rows_in_view(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), list);
    let found = ui.find(cx, "list");
    assert_eq!((found.role(), found.label()), (Some(Role::List), Some("Packs")));
    assert_eq!(found.bounds().size.height, px(300.));
    let row = ui.find_part(cx, "list", "row-0").expect("in view");
    // 40px and the 8px gap.
    assert_eq!(row.bounds().size.height, px(48.));
    assert!(ui.find_part(cx, "list", "row-20").is_none());
    ui.with(cx, |window, cx| {
        window.scroll(
            crate::common::part("list", "row-0"),
            gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-960.))),
            cx,
        )
    });
    ui.frame(cx);
    assert!(ui.find_part(cx, "list", "row-20").is_some());
}

fn disabling(s: &mut S, _: &mut Window, cx: &mut Cx) -> AnyElement {
    let host = cx.entity();
    let pick = cx.entity();
    let options = vec![SelectOption::new("a", "A"), SelectOption::new("b", "B")];
    div()
        .size_full()
        .flex()
        .child(Button::new("first", "first"))
        .child(
            Button::new("save", "Save")
                .disabled(s.disabled)
                .on_click(move |_, _, cx| host.change(cx, |host, _| host.state.disabled = true)),
        )
        .child(
            Select::new("select", "S", options, "a")
                .disabled(s.disabled)
                .on_change(move |_, _, cx| pick.change(cx, |host, _| host.state.disabled = true)),
        )
        .child(Button::new("last", "last"))
        .into_any_element()
}

#[gpui_kit::test]
fn a_control_disabled_while_focused_keeps_the_focus_for_tab(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), disabling);
    ui.click(cx, "select");
    ui.press(cx, "down");
    ui.press(cx, "enter");
    assert_eq!(ui.find(cx, "select").disabled(), Some(true));
    assert!(ui.focused(cx, "select"));
    ui.press(cx, "tab");
    assert!(ui.focused(cx, "last"));
}

fn named(s: &mut S, _: &mut Window, cx: &mut Cx) -> AnyElement {
    let press = cx.entity();
    div()
        .size_full()
        .child(
            Button::icon_only("undo", IconName::Undo2, "Undo")
                .variant(ButtonVariant::ToolbarActive)
                .pressed(true),
        )
        .child(IconButton::new("panel", IconName::SlidersHorizontal, "Panel").expanded(s.open))
        .child(
            ConfirmButton::new("confirm", "Delete", "Sure?", s.presses % 2 == 1)
                .on_click(move |_, _, cx| press.change(cx, |host, _| host.state.presses += 1)),
        )
        .into_any_element()
}

#[gpui_kit::test]
fn icon_buttons_have_names_and_states(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), named);
    let undo = ui.find(cx, "undo");
    assert_eq!((undo.label(), undo.checked()), (Some("Undo"), Some(true)));
    assert_eq!(ui.find(cx, "panel").expanded(), Some(false));
    // A double click is two presses, as in the app.
    ui.with(cx, |window, cx| window.double_click("confirm", cx));
    ui.frame(cx);
    assert_eq!(ui.read(cx, |s| s.presses), 2);
}

fn spinner(s: &mut S, _: &mut Window, _: &mut Cx) -> AnyElement {
    let icon = Icon::new(IconName::LoaderCircle);
    div().size_full().child(if s.spin { icon.spinning() } else { icon }).into_any_element()
}

#[gpui_kit::test]
fn a_spinner_renders_no_view_again(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S { spin: true, ..S::default() }, spinner);
    let renders = ui.host.read_with(cx, |host, _| host.renders);
    for _ in 0..30 {
        cx.executor().advance_clock(Duration::from_millis(16));
        ui.with(cx, |window, cx| {
            window.simulate_next_frame(cx);
        });
    }
    assert_eq!(ui.host.read_with(cx, |host, _| host.renders), renders);
}

struct Pane {
    renders: usize,
    name: SharedString,
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let name = self.name.clone();
        div().size_full().flex().flex_wrap().children(
            (0..50).map(|i| Button::new(gpui_kit::ElementId::Name(format!("{name}{i}").into()), "A")),
        )
    }
}

struct Panes {
    top: Entity<Pane>,
    bottom: Entity<Pane>,
}

impl Render for Panes {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let bottom =
            gpui_kit::AnyView::from(self.bottom.clone()).cached(StyleRefinement::default().size_full());
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().h(px(100.)).child(self.top.clone()))
            .child(div().h(px(400.)).child(bottom))
    }
}

#[gpui_kit::test]
fn a_cached_pane_is_not_rendered_again_for_hovers_beside_it(cx: &mut TestAppContext) {
    init(cx);
    let mut panes = None;
    let window = cx.open_window(size(px(800.), px(600.)), |window, cx| {
        let top = cx.new(|_| Pane { renders: 0, name: "a".into() });
        let bottom = cx.new(|_| Pane { renders: 0, name: "b".into() });
        let view = cx.new(|_| Panes { top, bottom });
        panes = Some(view.clone());
        Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let bottom = panes.expect("built").read_with(cx, |panes, _| panes.bottom.clone());
    let before = bottom.read_with(cx, |pane, _| pane.renders);
    for i in 0..20u8 {
        let at = point(px(5. + 15. * f32::from(i)), px(8.));
        let moved = MouseMoveEvent { position: at, pressed_button: None, modifiers: Modifiers::default() };
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(moved.to_platform_input(), cx);
        })
        .expect("open");
        cx.run_until_parked();
    }
    assert_eq!(bottom.read_with(cx, |pane, _| pane.renders), before);
}
