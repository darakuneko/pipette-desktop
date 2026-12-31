// SPDX-License-Identifier: GPL-2.0-or-later
//! A surface floating over the window whose place depends on its own size: it
//! is built and measured before it is placed, in the same frame.

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels,
    Point, Position, Style, Window,
};

type Build = Box<dyn FnOnce(&mut Window, &mut App) -> Option<(AnyElement, Point<Pixels>)>>;

/// Takes no room where it is put.
pub(super) struct Measured {
    build: Option<Build>,
    priority: usize,
}

impl Measured {
    /// `build` answers the surface, laid out with `layout_as_root`, and its
    /// top left corner in the window. A higher priority draws above.
    pub(super) fn new(
        priority: usize,
        build: impl FnOnce(&mut Window, &mut App) -> Option<(AnyElement, Point<Pixels>)> + 'static,
    ) -> Self {
        Self { build: Some(Box::new(build)), priority }
    }
}

impl Element for Measured {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style { position: Position::Absolute, ..Style::default() };
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((element, origin)) = self.build.take().and_then(|build| build(window, cx)) {
            window.defer_draw(element, origin, self.priority, None);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }
}
