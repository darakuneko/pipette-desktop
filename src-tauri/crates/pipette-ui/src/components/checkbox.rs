// SPDX-License-Identifier: GPL-2.0-or-later
//! A checkbox with its label (`<label><input type="checkbox">name</label>`):
//! a press on either toggles it, and so does Space. Its box is the app's own,
//! or the small one of an unstyled `<input type="checkbox">`.

use std::rc::Rc;

use gpui_kit::base::{Checkbox as BaseCheckbox, CheckboxState};
use gpui_kit::{
    App, ClickEvent, ElementId, IntoElement, KeyboardButton, ParentElement as _, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::*,
};

use super::{Icon, RemStyled as _, focus_ring, keeping_words, keyed_focus};
use crate::assets::IconName;
use crate::metrics::{LINE_SM, RADIUS, RADIUS_PX, TEXT_SM, rem, space};
use crate::theme::ActivePalette as _;

type ChangeHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: SharedString,
    checked: bool,
    hide_label: bool,
    native: bool,
    disabled: bool,
    description: Option<SharedString>,
    on_change: Option<ChangeHandler>,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, checked: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            checked,
            hide_label: false,
            native: false,
            disabled: false,
            description: None,
            on_change: None,
        }
    }

    /// The box alone, as in a table; the label stays its accessible name.
    pub fn hide_label(mut self) -> Self {
        self.hide_label = true;
        self
    }

    /// The box as the web view draws an unstyled checkbox.
    pub fn native(mut self) -> Self {
        self.native = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let focus = keyed_focus(&self.id, window, cx);
        let checked = self.checked;
        // `h-4 w-4`, or the web view's own 12px box with a 2px border.
        let (side, radius, border, check) = if self.native { (3., 2., 2., 8.) } else { (4., 3., 1., 12.) };
        let mark = div()
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(space(side))
            .rounded(rem(radius))
            .border_rem(border)
            .map(|this| {
                if checked {
                    this.border_color(palette.accent)
                        .bg(palette.accent)
                        .child(Icon::new(IconName::Check).size(rem(check)).color(palette.content_inverse))
                } else {
                    this.border_color(palette.edge_strong).bg(palette.surface_alt)
                }
            })
            .children(focus_ring(&focus, RADIUS_PX, window, cx));

        BaseCheckbox::new(self.id)
            .track_focus(&focus)
            .checked(checked)
            .disabled(self.disabled)
            .accessibility_label(self.label.clone())
            .when_some(self.description, |this, text| this.aria_description(text))
            .flex()
            .map(|this| keeping_words(this, &self.label))
            .items_center()
            .gap(space(1.5))
            .rounded(RADIUS)
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .when(!self.disabled, |this| this.cursor_pointer())
            .when(self.disabled, |this| this.opacity(0.5).cursor_not_allowed())
            .when_some(self.on_change, |this, on_change| {
                this.on_change(move |state, event, window, cx| {
                    // A native checkbox is not toggled by Enter.
                    let entered =
                        matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Enter);
                    if !entered {
                        on_change(state == CheckboxState::Checked, window, cx);
                    }
                })
            })
            .child(mark)
            .when(!self.hide_label, |this| this.child(div().min_w_0().child(self.label)))
    }
}
