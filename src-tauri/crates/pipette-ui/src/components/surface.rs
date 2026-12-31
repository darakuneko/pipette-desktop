// SPDX-License-Identifier: GPL-2.0-or-later
//! What the floating surfaces (tooltips, modals, popovers, lists) share: their
//! own text style, and the bubble of tooltips.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, DefiniteLength, FontWeight, Rems, Styled, TextOverflow, Window};

/// A line count no surface reaches.
const UNCLAMPED: usize = 1000;

/// Sets every text property a surface could inherit from the element it is
/// drawn in (`truncate`, `whitespace_nowrap`, a footer's small size), which a
/// surface on the page's body would not have. The colour is the caller's.
pub(crate) fn surface_text<E: Styled>(
    element: E,
    size: Rems,
    line: impl Into<DefiniteLength>,
    window: &Window,
    cx: &App,
) -> E {
    let element = element
        .font_family(cx.theme().font_family.clone())
        .text_size(size)
        .line_height(line)
        .font_weight(FontWeight::NORMAL)
        .not_italic()
        .text_decoration_none()
        .whitespace_normal()
        .text_left();
    let inherited = window.text_style();
    if inherited.text_overflow.is_none() && inherited.line_clamp.is_none() {
        return element;
    }
    // An inherited ellipsis cannot be unset; with room for this many lines it
    // never cuts. Only then, as a `truncate` inside the surface inherits the
    // line count too and would not cut either.
    element.text_overflow(TextOverflow::Truncate("".into())).line_clamp(UNCLAMPED)
}
