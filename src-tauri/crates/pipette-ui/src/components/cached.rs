// SPDX-License-Identifier: GPL-2.0-or-later
//! A view that is redrawn only when it changes, and stays readable by
//! assistive technology; and the drawing above the rest that such views may
//! be put in.

use std::cell::Cell;
use std::panic::Location;

use gpui_kit::{
    AnyElement, AnyView, App, Bounds, Deferred, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, ParentElement as _, Pixels, Refineable as _, Render,
    StyleRefinement, Styled as _, Window, deferred, div,
};

thread_local! {
    /// How many layers the element being drawn is inside.
    static LAYERS: Cell<usize> = const { Cell::new(0) };
}

/// `view` laid out by `style` and drawn from its last frame while it has not
/// changed. While assistive technology is connected it is drawn anew each
/// frame instead: a replayed frame adds nothing to the accessibility tree, so
/// a screen reader would lose everything in the view.
///
/// Use this wherever `AnyView::cached` would be used; what is drawn over the
/// window goes in [`layered`], where this draws the view anew each frame.
pub fn cached_view<V: Render>(view: &Entity<V>, style: StyleRefinement, window: &Window) -> AnyElement {
    let view = AnyView::from(view.clone());
    if !window.is_a11y_active() && LAYERS.get() == 0 {
        return view.cached(style).into_any_element();
    }
    let mut frame = div();
    frame.style().refine(&style);
    frame.child(view).into_any_element()
}

/// `child` drawn above the rest, as `deferred` draws it. Draw over the window
/// with this whatever holds or may come to hold a view; `deferred` is only for
/// text and shapes.
///
/// GPUI does not keep the place of a cached view up to date inside a deferred
/// draw: while the view around the layer is replayed from its last frame, so is
/// the layer, and the cached view in it keeps the place it had in an older
/// frame. The next time that view is replayed by itself, it takes the wrong
/// part of the last frame, and the app panics. So no view in a layer is cached.
pub fn layered(child: impl IntoElement) -> Deferred {
    deferred(InLayer(child.into_any_element()))
}

/// The child of a layer, marked as such while it is drawn.
struct InLayer(AnyElement);

/// Counts one layer until it is dropped.
struct Entered;

impl Entered {
    fn new() -> Self {
        LAYERS.set(LAYERS.get() + 1);
        Self
    }
}

impl Drop for Entered {
    fn drop(&mut self) {
        LAYERS.set(LAYERS.get() - 1);
    }
}

impl Element for InLayer {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let _entered = Entered::new();
        (self.0.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let _entered = Entered::new();
        self.0.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let _entered = Entered::new();
        self.0.paint(window, cx);
    }
}
