// SPDX-License-Identifier: GPL-2.0-or-later
//! A whole number in a range, as `<input type="number">` is used by the zoom
//! setting and the QMK settings: typed text is taken on Enter or when the
//! field loses the focus, and the arrows (keys or buttons) step at once.

use std::ops::RangeInclusive;

use gpui_kit::component::input::{Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Rems, RenderOnce, Role, SharedString, Styled as _, Subscription,
    TestSupportExt as _, Window, div, prelude::*,
};

use super::{Icon, RemStyled as _, child_id};
use crate::assets::IconName;
use crate::metrics::{LINE_SM, RADIUS, TEXT_SM, rem, space};
use crate::theme::ActivePalette as _;

/// What the field reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberEvent {
    /// The text was edited; `None` while it is no number. It is neither
    /// limited nor taken yet.
    Edit(Option<i64>),
    /// A new value, within the range.
    Commit(i64),
}

/// The text and value of one number input.
pub struct NumberState {
    input: Entity<InputState>,
    value: i64,
    range: RangeInclusive<i64>,
    /// How the typed text is read, given the current value.
    reading: fn(&str, i64) -> i64,
    _events: Subscription,
}

impl EventEmitter<NumberEvent> for NumberState {}

/// A field showing `value`, limited to `range`.
pub fn new_number_state(
    window: &mut Window,
    cx: &mut App,
    value: i64,
    range: RangeInclusive<i64>,
) -> Entity<NumberState> {
    cx.new(|cx| NumberState::new(value, range, window, cx))
}

impl NumberState {
    fn new(value: i64, range: RangeInclusive<i64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()));
        let events =
            cx.subscribe_in(&input, window, |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let edited = input.read(cx).value().trim().parse().ok();
                    cx.emit(NumberEvent::Edit(edited));
                }
                InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit(window, cx),
                InputEvent::Focus => {}
            });
        let reading = |text: &str, value| text.trim().parse().unwrap_or(value);
        Self { input, value, range, reading, _events: events }
    }

    pub fn value(&self) -> i64 {
        self.value
    }

    /// The text as typed.
    pub fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    /// Takes the value an owner read from the text by rules of its own, and
    /// leaves the text as typed.
    pub fn hold(&mut self, value: i64) {
        self.value = value;
    }

    /// Reads the typed text by `reading` instead of as a whole number: it is
    /// given the text and the current value.
    pub fn read_by(&mut self, reading: fn(&str, i64) -> i64) {
        self.reading = reading;
    }

    /// Shows a value from outside; nothing is reported.
    pub fn set_value(&mut self, value: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.value = value;
        self.show(window, cx);
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.value.to_string();
        if self.input.read(cx).value() != text.as_str() {
            self.input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
        cx.notify();
    }

    /// The typed text, or the value when it is no number.
    fn typed(&self, cx: &App) -> i64 {
        (self.reading)(&self.input.read(cx).value(), self.value)
    }

    fn take(&mut self, value: i64, window: &mut Window, cx: &mut Context<Self>) {
        let value = value.clamp(*self.range.start(), *self.range.end());
        let changed = value != self.value;
        self.value = value;
        self.show(window, cx);
        if changed {
            cx.emit(NumberEvent::Commit(value));
        }
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.typed(cx);
        self.take(typed, window, cx);
    }

    fn step(&mut self, by: i64, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.typed(cx).saturating_add(by);
        self.take(next, window, cx);
    }
}

#[derive(IntoElement)]
pub struct NumberInput {
    id: ElementId,
    state: Entity<NumberState>,
    label: SharedString,
    width: Rems,
    disabled: bool,
    /// The number at the left, as in a field that fills its row.
    start: bool,
}

impl NumberInput {
    pub fn new(
        id: impl Into<ElementId>,
        state: &Entity<NumberState>,
        label: impl Into<SharedString>,
    ) -> Self {
        // `w-20`.
        Self {
            id: id.into(),
            state: state.clone(),
            label: label.into(),
            width: space(20.),
            disabled: false,
            start: false,
        }
    }

    /// Aligns the number to the left.
    pub fn align_start(mut self) -> Self {
        self.start = true;
        self
    }

    pub fn width(mut self, width: Rems) -> Self {
        self.width = width;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for NumberInput {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let input = self.state.read(cx).input.clone();
        let disabled = self.disabled;
        // The arrows of the spinner: pointer only, as the field has the keys.
        let stepper = |name: &'static str, icon: IconName, by: i64| {
            let state = self.state.clone();
            div()
                .id(child_id(&self.id, name))
                .test_support()
                .flex()
                .items_center()
                .justify_center()
                .w(space(3.5))
                .h(space(3.))
                .when(!disabled, |this| {
                    this.cursor_pointer().on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.step(by, window, cx));
                    })
                })
                .child(Icon::new(icon).size(rem(10.)).color(palette.content_muted))
        };
        let arrows = div().flex().flex_col().child(stepper("up", IconName::ChevronUp, 1)).child(stepper(
            "down",
            IconName::ChevronDown,
            -1,
        ));

        let field = Input::new(&input)
            .id(self.id.clone())
            .role(Role::SpinButton)
            .aria_label(self.label)
            .disabled(disabled)
            .suffix(arrows);
        let field = Styled::h(field, rem(34.))
            .pl(space(2.5))
            .pr(space(1.))
            .py(space(1.5))
            .rounded(RADIUS)
            .border_rem(1.)
            .bg(palette.surface)
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .text_color(palette.content)
            .map(|this| if self.start { this.text_left() } else { this.text_right() });

        let up = self.state.clone();
        let down = self.state.clone();
        div()
            .flex_shrink_0()
            .w(self.width)
            // Before the input's own handling of the arrow keys.
            .capture_action(move |_: &MoveUp, window, cx| {
                cx.stop_propagation();
                up.update(cx, |state, cx| state.step(1, window, cx));
            })
            .capture_action(move |_: &MoveDown, window, cx| {
                cx.stop_propagation();
                down.update(cx, |state, cx| state.step(-1, window, cx));
            })
            .child(field)
    }
}
