// SPDX-License-Identifier: GPL-2.0-or-later
//! A scrolling area with a scrollbar that shows while there is more to see.

use gpui_kit::base::{Scrollbar, ScrollbarHandle, ScrollbarMode};
use gpui_kit::{
    Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, ScrollHandle, Stateful,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};

use super::child_id;
use crate::metrics::space;

/// `content` scrolled by `handle`, taking the room its parent leaves it.
/// `content` gets the id `id`.
pub(crate) fn scroll_area(id: ElementId, handle: &ScrollHandle, content: Stateful<Div>) -> Div {
    let area = content.flex_auto().min_h_0().overflow_y_scroll().track_scroll(handle).test_support();
    with_scrollbar(child_id(&id, "scrollbar"), handle, area)
}

/// `area` with the scrollbar of `handle` over its right edge.
pub(crate) fn with_scrollbar<H: ScrollbarHandle + Clone>(
    id: ElementId,
    handle: &H,
    area: impl IntoElement,
) -> Div {
    div().relative().flex().flex_col().flex_auto().min_h_0().min_w_0().child(area).child(
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .child(Scrollbar::vertical(handle).id(id).mode(ScrollbarMode::Always)),
    )
}

/// `content` scrolled sideways by `handle` where it is wider than the room
/// given, with a scrollbar then. `id` is the scrolled area's. The wheel's up
/// and down stay with what holds it.
pub(crate) fn sideways(id: ElementId, handle: &ScrollHandle, content: impl IntoElement) -> Div {
    let area = div()
        .id(id.clone())
        .flex()
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        // The scrollbar lies here, under the content.
        .pb(space(2.5))
        .track_scroll(handle)
        .test_support()
        .child(content);
    div().relative().flex().flex_col().min_w_0().child(area).child(
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .child(Scrollbar::horizontal(handle).id(child_id(&id, "scrollbar")).mode(ScrollbarMode::Always)),
    )
}
