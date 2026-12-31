// SPDX-License-Identifier: GPL-2.0-or-later
//! The bubble that follows the pointer over the drawn parts of a chart or a
//! timeline, shown at once.

use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement as _, Pixels, Point, SharedString, Styled as _, anchored,
    deferred, div, px,
};

use crate::components::RemStyled as _;
use crate::metrics::{LINE_XS, RADIUS, TEXT_XS, space};
use crate::theme::ActivePalette as _;

/// What a bubble says and where the pointer is.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Tip {
    /// The drawn part it is about, which alone takes it away again.
    pub source: usize,
    /// One line per row.
    pub text: SharedString,
    pub at: Point<Pixels>,
}

/// The view that holds the bubble takes it here: what a source shows, `None`
/// when the pointer left it.
pub(super) type OnTip = std::rc::Rc<dyn Fn(usize, Option<Tip>, &mut App)>;

/// Takes what `source` shows into `shown`; whether it changed.
pub(super) fn take(shown: &mut Option<Tip>, source: usize, next: Option<Tip>) -> bool {
    let keep = next.is_none() && shown.as_ref().is_some_and(|tip| tip.source != source);
    if keep || *shown == next {
        return false;
    }
    *shown = next;
    true
}

/// The bubble of `tip`, over everything else and inside the window.
pub(super) fn bubble(tip: &Tip, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let lines = tip.text.split('\n').map(|line| div().child(SharedString::from(line.to_owned())));
    let body = div()
        .flex()
        .flex_col()
        .px(space(2.))
        .py(space(1.))
        .rounded(RADIUS)
        .border_rem(1.)
        .border_color(palette.edge)
        .bg(palette.surface)
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .text_color(palette.content)
        .children(lines);
    let at = tip.at + gpui_kit::point(px(12.), px(12.));
    deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(body))
        .with_priority(10_000)
        .into_any_element()
}
