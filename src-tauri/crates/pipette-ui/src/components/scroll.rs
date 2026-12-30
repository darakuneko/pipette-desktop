// SPDX-License-Identifier: GPL-2.0-or-later
//! A scrolling area with a scrollbar that shows while there is more to see.

use gpui_kit::base::{Scrollbar, ScrollbarHandle, ScrollbarMode};
use gpui_kit::{
    Div, ElementId, IntoElement, ParentElement as _, ScrollHandle, Stateful, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, div,
};

use super::child_id;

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
