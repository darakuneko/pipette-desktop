// SPDX-License-Identifier: GPL-2.0-or-later
//! A button that is only an icon (`ICON_BTN_BASE`: `rounded p-1`), such as a
//! modal's close button.

use std::rc::Rc;

use gpui_kit::accesskit::Toggled;
use gpui_kit::base::Button as BaseButton;
use gpui_kit::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Rems,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, prelude::*,
};

use super::{Icon, focus_ring, keyed_focus};
use crate::assets::IconName;
use crate::metrics::{ICON_MD, RADIUS, RADIUS_PX, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The colour of the icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconButtonTone {
    /// Muted, the content colour on hover.
    #[default]
    Muted,
    Warning,
    Danger,
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: IconName,
    /// What the button does, for the accessibility tree.
    label: SharedString,
    size: Rems,
    tone: IconButtonTone,
    disabled: bool,
    pressed: Option<bool>,
    expanded: Option<bool>,
    description: Option<SharedString>,
    focus: Option<FocusHandle>,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: IconName, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            size: ICON_MD,
            tone: IconButtonTone::default(),
            disabled: false,
            pressed: None,
            expanded: None,
            description: None,
            focus: None,
            on_click: None,
        }
    }

    /// The size of the icon.
    pub fn size(mut self, size: Rems) -> Self {
        self.size = size;
        self
    }

    pub fn tone(mut self, tone: IconButtonTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The state of a button that stays pressed (`aria-pressed`).
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// Whether what the button opens is open (`aria-expanded`).
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let focus = self.focus.take().unwrap_or_else(|| keyed_focus(&self.id, window, cx));
        let (color, hover) = match self.tone {
            IconButtonTone::Muted => (palette.content_muted, palette.content),
            IconButtonTone::Warning => (palette.warning, with_alpha(palette.warning, 0.8)),
            IconButtonTone::Danger => (palette.danger, with_alpha(palette.danger, 0.8)),
        };
        let disabled = self.disabled;
        let group = SharedString::from("icon-button");
        let mut icon = Icon::new(self.icon).size(self.size).color(color);
        if !disabled {
            icon = icon.group_hover_color(group.clone(), hover);
        }
        BaseButton::new(self.id)
            .track_focus(&focus)
            .disabled(disabled)
            .accessibility_label(self.label)
            .group(group)
            .relative()
            .flex()
            .flex_shrink_0()
            .p(space(1.))
            .rounded(RADIUS)
            .when_some(self.pressed, |this, pressed| {
                this.aria_toggled(if pressed { Toggled::True } else { Toggled::False })
            })
            .when_some(self.expanded, |this, expanded| this.aria_expanded(expanded))
            .when_some(self.description, |this, text| this.aria_description(text))
            .when(!disabled, |this| this.cursor_pointer())
            .when(disabled, |this| this.opacity(0.5))
            .when_some(self.on_click, |this, on_click| {
                this.on_click(move |event, window, cx| on_click(event, window, cx))
            })
            .child(icon)
            .children(focus_ring(&focus, RADIUS_PX, window, cx))
    }
}
