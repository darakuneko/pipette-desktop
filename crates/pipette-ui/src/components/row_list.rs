// SPDX-License-Identifier: GPL-2.0-or-later
//! A list of any number of rows of one height, with a scrollbar; only the
//! rows in view are built. [`ListRow`] is the app's row (`PackListRow`).

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, Refineable as _, Rems,
    RenderOnce, Role, ScrollStrategy, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled,
    TestSupportExt as _, UniformListScrollHandle, Window, div, uniform_list,
};

use super::scroll::with_scrollbar;
use super::{RemStyled as _, child_id};
use crate::metrics::{LINE_SM, RADIUS, TEXT_SM, space};
use crate::theme::ActivePalette as _;

type RenderRow = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

#[derive(IntoElement)]
pub struct RowList {
    id: ElementId,
    label: SharedString,
    count: usize,
    row_height: Rems,
    gap: Rems,
    scroll: Option<UniformListScrollHandle>,
    render: RenderRow,
    style: StyleRefinement,
}

impl RowList {
    /// `count` rows of `row_height`, each built by `render` while in view. The
    /// list takes the room its parent leaves it.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        count: usize,
        row_height: Rems,
        render: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            count,
            row_height,
            gap: space(2.),
            scroll: None,
            render: Rc::new(render),
            style: StyleRefinement::default(),
        }
    }

    /// The room between rows.
    pub fn gap(mut self, gap: Rems) -> Self {
        self.gap = gap;
        self
    }

    /// The caller's handle, to scroll to a row.
    pub fn track_scroll(mut self, scroll: &UniformListScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }

    /// Brings the row `index` of `scroll` into view.
    pub fn scroll_to(scroll: &UniformListScrollHandle, index: usize) {
        scroll.scroll_to_item(index, ScrollStrategy::Nearest);
    }
}

impl Styled for RowList {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for RowList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll = self.scroll.unwrap_or_else(|| {
            window
                .use_keyed_state(child_id(&self.id, "scroll"), cx, |_, _| UniformListScrollHandle::new())
                .read(cx)
                .clone()
        });
        let (height, gap, render) = (self.row_height, self.gap, self.render);
        let id = self.id.clone();
        let rows =
            uniform_list(child_id(&self.id, "rows"), self.count, move |range: Range<usize>, window, cx| {
                range
                    .map(|index| {
                        div()
                            .id(child_id(&id, format!("row-{index}")))
                            .test_support()
                            .role(Role::ListItem)
                            .flex()
                            .flex_col()
                            .w_full()
                            .h(gpui_kit::Rems(height.0 + gap.0))
                            .pb(gap)
                            .child(render(index, window, cx))
                    })
                    .collect::<Vec<_>>()
            })
            .flex_auto()
            .min_h_0()
            .track_scroll(&scroll);

        let mut list = div()
            .id(self.id.clone())
            .test_support()
            .role(Role::List)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .flex_auto()
            .min_h_0();
        list.style().refine(&self.style);
        list.child(with_scrollbar(child_id(&self.id, "scrollbar"), &scroll, rows))
    }
}

/// The app's row: `rounded border border-edge bg-surface px-3 py-2`, with the
/// accent border while it is the chosen one.
#[derive(IntoElement, Default)]
pub struct ListRow {
    active: bool,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl ListRow {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
}

impl Styled for ListRow {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ListRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ListRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let mut row = div()
            .flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .gap(space(3.))
            .px(space(3.))
            .py(space(2.))
            .rounded(RADIUS)
            .border_rem(1.)
            .border_color(if self.active { palette.accent } else { palette.edge })
            .bg(palette.surface)
            .text_size(TEXT_SM)
            .line_height(LINE_SM);
        row.style().refine(&self.style);
        row.children(self.children)
    }
}
