// SPDX-License-Identifier: GPL-2.0-or-later
//! The element the keyboard is painted in. It takes the pointer's events for
//! the view, also those outside its bounds, which end a drag.

use gpui_kit::{
    App, Bounds, CursorStyle, DispatchPhase, Element, ElementId, Entity, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, LayoutId, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Style, Window,
};

use super::text::label_fonts;
use super::view::KeyboardView;
use crate::metrics::REM_PX;

/// Kept in the window while the keyboard is drawn: its release tells the view
/// that no frame draws it any more.
struct OnScreen;

pub(super) struct Canvas {
    view: Entity<KeyboardView>,
}

impl Canvas {
    pub(super) fn new(view: Entity<KeyboardView>) -> Self {
        Self { view }
    }
}

impl Element for Canvas {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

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
        let size = self.view.read(cx).size(window);
        let mut style = Style::default();
        style.size.width = size.width.into();
        style.size.height = size.height.into();
        style.flex_shrink = 0.;
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        let fonts = label_fonts(cx);
        self.view.update(cx, |view, cx| {
            let zoom = window.rem_size().as_f32() / REM_PX;
            // A keyboard that moves or zooms under a still pointer leaves the
            // hover behind. Its events cannot be sent while it is laid out.
            if (view.area != bounds || view.zoom != zoom) && view.hovered().is_some() {
                let moved = cx.weak_entity();
                cx.defer(move |cx| {
                    moved.update(cx, |view, cx| view.end_hover(cx)).ok();
                });
            }
            view.area = bounds;
            view.zoom = zoom;
            let frame = view.frame(bounds.origin);
            view.cache.prepare(&view.scene, view.revision(), frame, fonts, window);
        });
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.view.update(cx, |view, cx| view.paint(window, cx));
        let shown = self.view.downgrade();
        window.use_keyed_state("on-screen", cx, |_, cx| {
            cx.on_release(move |_: &mut OnScreen, cx| {
                shown.update(cx, |view, cx| view.cancel_pointer(None, cx)).ok();
            })
            .detach();
            OnScreen
        });

        let view = self.view.read(cx);
        if view.dragging().is_some() {
            // The pointer stays this widget's while it drags, also outside.
            window.capture_pointer(hitbox.id);
            window.set_cursor_style(CursorStyle::ClosedHand, hitbox);
        } else if view.points_at_clickable() {
            window.set_cursor_style(CursorStyle::PointingHand, hitbox);
        }

        let (view, hit) = (self.view.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                let over = hit.is_hovered_at(event.position, window);
                view.update(cx, |view, cx| view.mouse_down(event, over, window, cx));
            }
        });
        let (view, hit) = (self.view.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                let over = hit.is_hovered_at(event.position, window);
                view.update(cx, |view, cx| view.mouse_move(event, over, window, cx));
            }
        });
        let (view, hit) = (self.view.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                let over = hit.is_hovered_at(event.position, window);
                view.update(cx, |view, cx| view.mouse_up(event, over, window, cx));
            }
        });
        let view = self.view.clone();
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            if phase == DispatchPhase::Bubble {
                view.update(cx, |view, cx| view.end_hover(cx));
            }
        });
    }
}
