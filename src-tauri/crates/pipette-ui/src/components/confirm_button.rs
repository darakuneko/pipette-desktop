// SPDX-License-Identifier: GPL-2.0-or-later
//! The two-click confirmation: ConfirmButton.tsx and useConfirmAction.ts.
//! The first press arms the button, the second runs the action.

use std::rc::Rc;

use gpui_kit::base::Button as BaseButton;
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::*,
};

use super::{RemStyled as _, focus_ring, keeping_words, keyed_focus};
use crate::metrics::{LINE_SM, RADIUS, RADIUS_PX, TEXT_SM, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// Whether a confirmation is armed. The view that owns the action keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConfirmAction {
    pub confirming: bool,
}

impl ConfirmAction {
    /// A press: true when the action is to run now.
    #[must_use]
    pub fn trigger(&mut self) -> bool {
        self.confirming = !self.confirming;
        !self.confirming
    }

    /// Disarms without running.
    pub fn reset(&mut self) {
        self.confirming = false;
    }
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ConfirmButton {
    id: ElementId,
    label: SharedString,
    confirm_label: SharedString,
    confirming: bool,
    disabled: bool,
    description: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

impl ConfirmButton {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        confirm_label: impl Into<SharedString>,
        confirming: bool,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            confirm_label: confirm_label.into(),
            confirming,
            disabled: false,
            description: None,
            on_click: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Called for both presses; see [`ConfirmAction::trigger`].
    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ConfirmButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let focus = keyed_focus(&self.id, window, cx);
        let disabled = self.disabled;
        let label = if self.confirming { self.confirm_label } else { self.label };
        let (border, hover) = if self.confirming {
            (palette.danger, with_alpha(palette.danger, 0.1))
        } else {
            (palette.edge, palette.surface_dim)
        };
        BaseButton::new(self.id)
            .track_focus(&focus)
            .disabled(disabled)
            .accessibility_label(label.clone())
            .relative()
            .flex()
            .map(|this| keeping_words(this, &label))
            .when_some(self.description, |this, text| this.aria_description(text))
            .px(space(4.))
            .py(space(2.))
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .rounded(RADIUS)
            .border_rem(1.)
            .border_color(border)
            .when(self.confirming, |this| this.text_color(palette.danger))
            .when(!disabled, |this| this.cursor_pointer().hover(move |style| style.bg(hover)))
            .when(disabled, |this| this.opacity(0.5))
            .when_some(self.on_click, |this, on_click| {
                this.on_click(move |event, window, cx| on_click(event, window, cx))
            })
            .child(div().min_w_0().child(label))
            .children(focus_ring(&focus, RADIUS_PX, window, cx))
    }
}
