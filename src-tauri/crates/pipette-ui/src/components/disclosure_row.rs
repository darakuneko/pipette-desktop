// SPDX-License-Identifier: GPL-2.0-or-later
//! The button heading a collapsible group of a tree (DisclosureRow.tsx).

use std::rc::Rc;

use gpui_kit::base::Button as BaseButton;
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Rems, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::*,
};

use super::{focus_ring, keyed_focus};
use crate::metrics::{LINE_SM, TEXT_3XS, TEXT_SM, rem, space};
use crate::theme::ActivePalette as _;

type ToggleHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct DisclosureRow {
    id: ElementId,
    label: SharedString,
    open: bool,
    indent: Rems,
    on_toggle: Option<ToggleHandler>,
}

impl DisclosureRow {
    /// The caller draws the group's rows while `open`.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, open: bool) -> Self {
        Self { id: id.into(), label: label.into(), open, indent: rem(0.), on_toggle: None }
    }

    /// The room before the chevron, for a level of a tree.
    pub fn indent(mut self, indent: Rems) -> Self {
        self.indent = indent;
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for DisclosureRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let focus = keyed_focus(&self.id, window, cx);
        let hover = palette.content;
        BaseButton::new(self.id)
            .track_focus(&focus)
            .accessibility_label(self.label.clone())
            .aria_expanded(self.open)
            .relative()
            .flex()
            .flex_shrink_0()
            .w_full()
            .justify_start()
            .gap(space(1.))
            .pl(self.indent)
            .py(space(1.))
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .text_color(palette.content_secondary)
            .cursor_pointer()
            .hover(move |style| style.text_color(hover))
            .when_some(self.on_toggle, |this, on_toggle| {
                this.on_click(move |_, window, cx| on_toggle(window, cx))
            })
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(TEXT_3XS)
                    .text_color(palette.content_muted)
                    .child(if self.open { "\u{25BC}" } else { "\u{25B6}" }),
            )
            .child(div().min_w_0().truncate().child(self.label))
            .children(focus_ring(&focus, 0., window, cx))
    }
}
