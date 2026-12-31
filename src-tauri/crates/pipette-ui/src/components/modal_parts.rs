// SPDX-License-Identifier: GPL-2.0-or-later
//! The scrolling body and the footer of a modal, and the panel under its tabs.

use std::collections::HashMap;

use gpui_kit::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement, Refineable as _,
    RenderOnce, Role, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement as _, StyleRefinement,
    Styled, Window, div, prelude::*,
};

use super::scroll::scroll_area;
use super::{RemStyled as _, child_id};
use crate::metrics::space;
use crate::theme::ActivePalette as _;

/// The scroll position of each tab a body has shown.
#[derive(Default)]
struct Positions(HashMap<SharedString, ScrollHandle>);

/// The scroll handle of the body `id` for the tab `tab`.
fn scroll_handle(id: &ElementId, tab: &SharedString, window: &mut Window, cx: &mut App) -> ScrollHandle {
    let positions = window.use_keyed_state(child_id(id, "positions"), cx, |_, _| Positions::default());
    positions.update(cx, |positions, _| positions.0.entry(tab.clone()).or_default().clone())
}

fn body(
    id: ElementId,
    tab: SharedString,
    content: Stateful<Div>,
    style: &StyleRefinement,
    children: Vec<AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    // A scroll handle of its own per tab carries the position of each.
    let handle = scroll_handle(&id, &tab, window, cx);
    let mut content = content.flex().flex_col().px(space(5.)).pb(space(5.));
    content.style().refine(style);
    // GPUI takes an element without children to be as much content as it has
    // room, so that its padding would be there to scroll to.
    let mut children = children;
    if children.is_empty() {
        children.push(div().into_any_element());
    }
    scroll_area(id, &handle, content.children(children))
}

/// The part of a modal that scrolls, between its header and footer, `px-5
/// pb-5` unless styled. It shows a scrollbar while there is more to see.
#[derive(IntoElement)]
pub struct ModalBody {
    id: ElementId,
    tab: SharedString,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl ModalBody {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            tab: SharedString::default(),
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    /// What the body shows; each keeps its own scroll position.
    pub fn tab(mut self, tab: impl Into<SharedString>) -> Self {
        self.tab = tab.into();
        self
    }
}

impl Styled for ModalBody {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ModalBody {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ModalBody {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let content = div().id(self.id.clone());
        body(self.id, self.tab, content, &self.style, self.children, window, cx)
    }
}

/// The content of the active tab (`ModalTabPanel`): a scrolling body that is
/// a tab panel, keeping a scroll position for each tab.
#[derive(IntoElement)]
pub struct TabPanel {
    id: ElementId,
    tab: SharedString,
    /// The active tab's text, the panel's accessible name.
    label: SharedString,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl TabPanel {
    pub fn new(
        id: impl Into<ElementId>,
        tab: impl Into<SharedString>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            tab: tab.into(),
            label: label.into(),
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }
}

impl Styled for TabPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for TabPanel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for TabPanel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let content = div().id(self.id.clone()).role(Role::TabPanel).aria_label(self.label);
        body(self.id, self.tab, content, &self.style, self.children, window, cx)
    }
}

/// The buttons under a modal's body; they stay while the body scrolls.
#[derive(IntoElement, Default)]
pub struct ModalFooter {
    divided: bool,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl ModalFooter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Over a border, as a footer under a canvas is.
    pub fn divided(mut self) -> Self {
        self.divided = true;
        self
    }
}

impl Styled for ModalFooter {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ModalFooter {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ModalFooter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let mut footer = div()
            .flex()
            .flex_shrink_0()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(space(2.))
            .px(space(5.))
            .py(space(3.))
            .when(self.divided, |this| this.border_top_rem(1.).border_color(palette.edge));
        footer.style().refine(&self.style);
        footer.children(self.children)
    }
}
