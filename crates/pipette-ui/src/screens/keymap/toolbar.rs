// SPDX-License-Identifier: GPL-2.0-or-later
//! The buttons beside the keymap (keymap-editor-toolbar.tsx).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{App, ClickEvent, ElementId, IntoElement, SharedString, Styled as _, Window};

use crate::assets::IconName;
use crate::components::{Button, ButtonVariant, Side, Tooltip};
use crate::metrics::{ICON_MD, rem};

/// The size of a square toolbar button and of the scale display.
pub(super) const BUTTON_SIZE: f32 = 34.;
/// The width of the columns beside the keymap (`PANEL_COLLAPSED_WIDTH`).
pub(super) const COLUMN_WIDTH: f32 = 50.;

/// One square button with its tooltip.
pub(super) struct ToolButton {
    pub(super) id: &'static str,
    pub(super) icon: IconName,
    pub(super) label: SharedString,
    pub(super) active: bool,
    pub(super) disabled: bool,
    pub(super) side: Side,
}

impl ToolButton {
    pub(super) fn render(
        self,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let variant = if self.active { ButtonVariant::ToolbarActive } else { ButtonVariant::ToolbarInactive };
        let button = Button::icon_only(self.id, self.icon, self.label.clone())
            .icon_size(ICON_MD)
            .variant(variant)
            .disabled(self.disabled)
            .w(rem(BUTTON_SIZE))
            .h(rem(BUTTON_SIZE))
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .when(self.disabled, |button| button.opacity(0.3))
            .on_click(on_click);
        Tooltip::new(ElementId::Name(format!("{}-tip", self.id).into()), self.label, button).side(self.side)
    }
}
