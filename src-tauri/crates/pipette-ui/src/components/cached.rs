// SPDX-License-Identifier: GPL-2.0-or-later
//! A view that is redrawn only when it changes, and stays readable by
//! assistive technology.

use gpui_kit::{
    AnyElement, AnyView, Entity, IntoElement, ParentElement as _, Refineable as _, Render, StyleRefinement,
    Styled as _, Window, div,
};

/// `view` laid out by `style` and drawn from its last frame while it has not
/// changed. While assistive technology is connected it is drawn anew each
/// frame instead: a replayed frame adds nothing to the accessibility tree, so
/// a screen reader would lose everything in the view.
///
/// Use this wherever `AnyView::cached` would be used.
pub fn cached_view<V: Render>(view: &Entity<V>, style: StyleRefinement, window: &Window) -> AnyElement {
    let view = AnyView::from(view.clone());
    if !window.is_a11y_active() {
        return view.cached(style).into_any_element();
    }
    let mut frame = div();
    frame.style().refine(&style);
    frame.child(view).into_any_element()
}
