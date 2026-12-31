// SPDX-License-Identifier: GPL-2.0-or-later
//! Tabs with an indicator under the active one: a modal's tabs
//! (modal-tabs.tsx), the keycode picker's (KeycodeTabBar.tsx), the pack
//! modals' (PackTabButton.tsx) and the Menu panel's
//! (KeycodesOverlayPanel.tsx). Each tab is a tab stop of its own.

use std::rc::Rc;

use gpui_kit::base::Button as BaseButton;
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    prelude::*,
};

use super::{RemStyled as _, focus_ring, keeping_words, keyed_focus};
use crate::metrics::{LINE_SM, LINE_XS, TEXT_SM, TEXT_XS, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabStyle {
    #[default]
    Modal,
    Picker,
    /// Tabs sharing the width equally.
    Pack,
    /// Small tabs sharing the width equally.
    Overlay,
}

type ChangeHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct TabBar {
    /// The element id of the bar; a tab is `{id}-tab-{tab id}`.
    id: SharedString,
    tabs: Vec<(SharedString, SharedString)>,
    active: SharedString,
    style: TabStyle,
    on_change: Option<ChangeHandler>,
}

impl TabBar {
    pub fn new(id: impl Into<SharedString>, active: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            tabs: Vec::new(),
            active: active.into(),
            style: TabStyle::default(),
            on_change: None,
        }
    }

    pub fn tab(mut self, id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.tabs.push((id.into(), label.into()));
        self
    }

    pub fn style(mut self, style: TabStyle) -> Self {
        self.style = style;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for TabBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let style = self.style;
        let tabs: Vec<AnyElement> = self
            .tabs
            .into_iter()
            .map(|(tab, label)| {
                let id = ElementId::Name(format!("{}-tab-{tab}", self.id).into());
                let focus = keyed_focus(&id, window, cx);
                let active = tab == self.active;
                let on_change = self.on_change.clone();
                let (text, indicator, weight, hover) = match (style, active) {
                    (TabStyle::Modal, true) => {
                        (palette.content, Some(palette.accent), FontWeight::MEDIUM, None)
                    }
                    (TabStyle::Modal, false) => {
                        (palette.content_muted, None, FontWeight::MEDIUM, Some(palette.content))
                    }
                    (TabStyle::Picker, true) => {
                        (palette.accent, Some(palette.accent), FontWeight::SEMIBOLD, None)
                    }
                    (TabStyle::Picker, false) => {
                        (palette.content_secondary, None, FontWeight::NORMAL, Some(palette.content))
                    }
                    (TabStyle::Pack, true) => {
                        (palette.accent, Some(palette.accent), FontWeight::MEDIUM, None)
                    }
                    (TabStyle::Pack, false) => {
                        (palette.content_secondary, None, FontWeight::MEDIUM, Some(palette.content))
                    }
                    (TabStyle::Overlay, true) => {
                        (palette.content, Some(palette.accent), FontWeight::MEDIUM, None)
                    }
                    (TabStyle::Overlay, false) => {
                        (palette.content_muted, None, FontWeight::MEDIUM, Some(palette.content))
                    }
                };
                BaseButton::new(id)
                    .track_focus(&focus)
                    .role(Role::Tab)
                    .accessibility_label(label.clone())
                    .aria_selected(active)
                    .relative()
                    .flex()
                    .map(|this| keeping_words(this, &label))
                    .cursor_pointer()
                    .text_color(text)
                    .font_weight(weight)
                    .map(|this| match style {
                        TabStyle::Picker => this
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .px(space(3.))
                            .py(space(1.5))
                            .text_size(TEXT_XS)
                            .line_height(LINE_XS),
                        TabStyle::Overlay => {
                            this.justify_center().py(space(1.5)).text_size(TEXT_XS).line_height(LINE_XS)
                        }
                        _ => this.px(space(4.)).py(space(2.)).text_size(TEXT_SM).line_height(LINE_SM),
                    })
                    .when(matches!(style, TabStyle::Pack | TabStyle::Overlay), |this| this.flex_1())
                    // An inactive pack tab has no border at all.
                    .when(style != TabStyle::Pack || active, |this| {
                        this.border_bottom_rem(2.)
                            .border_color(indicator.unwrap_or_else(|| with_alpha(palette.accent, 0.)))
                    })
                    .when_some(hover, |this, color| this.hover(move |style| style.text_color(color)))
                    .when_some(on_change, |this, on_change| {
                        this.on_click(move |_, window, cx| on_change(&tab, window, cx))
                    })
                    .child(div().min_w_0().child(label))
                    .children(focus_ring(&focus, 0., window, cx))
                    .into_any_element()
            })
            .collect();

        div()
            .id(ElementId::Name(self.id))
            .test_support()
            .role(Role::TabList)
            .flex()
            .flex_shrink_0()
            .border_bottom_rem(1.)
            .border_color(palette.edge)
            .map(|this| match style {
                TabStyle::Modal => this.px(space(5.)),
                TabStyle::Picker => this.px(space(3.)).pt(space(1.)).border_color(palette.edge_subtle),
                TabStyle::Pack | TabStyle::Overlay => this,
            })
            .children(tabs)
    }
}
