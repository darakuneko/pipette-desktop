// SPDX-License-Identifier: GPL-2.0-or-later
//! A range slider (`<input type="range">`), as the lighting editor uses it:
//! the owner keeps the state and takes [`SliderEvent::Change`] while the
//! thumb moves.

pub use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};

use gpui_kit::component::slider::Slider as KitSlider;
use gpui_kit::{
    App, AppContext as _, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, TestSupportExt as _, Window, div,
};

/// A slider of whole steps over `min..=max`, at `value`.
pub fn new_slider_state(cx: &mut App, value: f32, min: f32, max: f32) -> Entity<SliderState> {
    cx.new(|_| SliderState::new().min(min).max(max).step(1.).default_value(value))
}

#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    state: Entity<SliderState>,
    label: SharedString,
    disabled: bool,
}

impl Slider {
    pub fn new(
        id: impl Into<ElementId>,
        state: &Entity<SliderState>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self { id: id.into(), state: state.clone(), label: label.into(), disabled: false }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        // `flex-1`: it takes the room of its row.
        div()
            .id(self.id)
            .test_support()
            .flex()
            .flex_1()
            .min_w_0()
            .child(KitSlider::new(&self.state).accessibility_label(self.label).disabled(self.disabled))
    }
}
