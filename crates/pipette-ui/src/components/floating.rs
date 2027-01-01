// SPDX-License-Identifier: GPL-2.0-or-later
//! An element with a surface floating above everything next to it: the
//! tooltip's bubble, a select's list. The surface is built once the trigger's
//! place is known and measured before it is placed, in the same frame.

use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, Point, Size, Window,
};

type Build = Box<dyn FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> AnyElement>;
type Place = Box<dyn Fn(Bounds<Pixels>, Size<Pixels>, &Window, &App) -> Point<Pixels>>;

struct Surface {
    build: Build,
    place: Place,
    priority: usize,
}

pub(crate) struct Floating {
    trigger: AnyElement,
    surface: Option<Surface>,
}

impl Floating {
    pub(crate) fn new(trigger: impl IntoElement) -> Self {
        Self { trigger: trigger.into_any_element(), surface: None }
    }

    /// Shows a surface: `build` gets the trigger's bounds, `place` those and
    /// the surface's size and answers its top left corner in the window.
    /// Higher priorities draw above lower ones.
    pub(crate) fn surface(
        mut self,
        priority: usize,
        build: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> AnyElement + 'static,
        place: impl Fn(Bounds<Pixels>, Size<Pixels>, &Window, &App) -> Point<Pixels> + 'static,
    ) -> Self {
        self.surface = Some(Surface { build: Box::new(build), place: Box::new(place), priority });
        self
    }
}

impl Element for Floating {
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
        (self.trigger.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.trigger.prepaint(window, cx);
        let Some(surface) = self.surface.take() else {
            return;
        };
        let mut element = (surface.build)(bounds, window, cx);
        let space = gpui_kit::size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let size = element.layout_as_root(space, window, cx);
        let origin = (surface.place)(bounds, size, window, cx);
        window.defer_draw(element, origin, surface.priority, None);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.trigger.paint(window, cx);
    }
}
