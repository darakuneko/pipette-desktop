// SPDX-License-Identifier: GPL-2.0-or-later
//! A setting's row: its name on the left, a toggle on the right
//! (`ToggleRow` and `SettingsToggleRow` in modal-controls.tsx).

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    Window, div,
};

use super::{RemStyled as _, Toggle, Tooltip, child_id};
use crate::metrics::{LINE_SM, LINE_XS, RADIUS_LG, TEXT_SM, TEXT_XS, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

type ChangeHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ToggleRow {
    id: ElementId,
    label: SharedString,
    on: bool,
    description: Option<SharedString>,
    detail: Option<SharedString>,
    detail_is_error: bool,
    secondary: bool,
    hint: Option<SharedString>,
    disabled: bool,
    on_change: Option<ChangeHandler>,
}

impl ToggleRow {
    /// `id` names the row; the switch is its `toggle` part ([`child_id`]).
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on,
            description: None,
            detail: None,
            detail_is_error: false,
            secondary: false,
            hint: None,
            disabled: false,
            on_change: None,
        }
    }

    /// A muted line under the name; the settings rows with one show the name
    /// in the secondary colour.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self.secondary = true;
        self
    }

    /// Another muted line, such as a path, under the description.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// A line under the description telling what went wrong, in the danger
    /// colour.
    pub fn error_detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self.detail_is_error = true;
        self
    }

    /// The name in the secondary colour.
    pub fn secondary(mut self) -> Self {
        self.secondary = true;
        self
    }

    /// A hover hint on the switch; it may say what the state does.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ToggleRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let color = if self.secondary { palette.content_secondary } else { palette.content };
        let muted = |text: SharedString| {
            div().text_size(TEXT_XS).line_height(LINE_XS).text_color(palette.content_muted).child(text)
        };
        let text = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(space(0.5))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color)
                    .child(self.label.clone()),
            )
            .children(self.description.map(muted))
            .children(self.detail.map(|detail| {
                let color = if self.detail_is_error { palette.danger } else { palette.content_muted };
                muted(detail.clone())
                    .id(child_id(&self.id, "detail"))
                    .role(Role::Label)
                    .aria_label(detail)
                    .test_support()
                    .text_color(color)
            }));

        let mut toggle =
            Toggle::new(child_id(&self.id, "toggle"), self.label, self.on).disabled(self.disabled);
        if let Some(handler) = self.on_change {
            toggle = toggle.on_change(move |on, window, cx| handler(on, window, cx));
        }
        let toggle: AnyElement = match self.hint {
            Some(hint) => Tooltip::new(child_id(&self.id, "hint"), hint, toggle).into_any_element(),
            None => toggle.into_any_element(),
        };

        div()
            .id(self.id)
            .test_support()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(4.))
            .px(space(4.))
            .py(space(3.))
            .rounded(RADIUS_LG)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(with_alpha(palette.surface, 0.2))
            .child(text)
            .child(div().flex_shrink_0().child(toggle))
    }
}
