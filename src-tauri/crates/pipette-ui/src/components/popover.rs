// SPDX-License-Identifier: GPL-2.0-or-later
//! A surface anchored to any bounds in the window (`AnchoredPopover`), such
//! as a key of the keyboard: it closes on a press outside it and its anchor,
//! and on Escape.
//!
//! The caller draws it while it is open. A press outside goes on to what is
//! under it, as in the React popover, except over a modal's backdrop, which
//! the first press does not close; see [`Popover::consume_outside_press`].

use std::rc::Rc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    Pixels, Refineable as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    StyleRefinement, Styled, Subscription, TestSupportExt as _, Window, anchored, deferred, div, point,
    prelude::*, relative,
};

use super::RemStyled as _;
use super::layers::{self, LayerKind};
use super::surface::surface_text;
use crate::metrics::{Elevation, RADIUS_LG, TEXT_BASE, VIEWPORT_MARGIN_PX, to_pixels};
use crate::theme::ActivePalette as _;

/// The gap to the anchor (`DEFAULT_OFFSET_PX`).
const OFFSET_PX: f32 = 4.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PopoverSide {
    #[default]
    Below,
    Above,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PopoverAlign {
    /// Left edges aligned.
    #[default]
    Start,
    /// Right edges aligned.
    End,
}

type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Popover {
    id: ElementId,
    label: SharedString,
    anchor: Bounds<Pixels>,
    side: PopoverSide,
    align: PopoverAlign,
    offset: f32,
    match_anchor_width: bool,
    consume: bool,
    on_close: Option<CloseHandler>,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl Popover {
    /// `anchor` is in window coordinates.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, anchor: Bounds<Pixels>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            anchor,
            side: PopoverSide::default(),
            align: PopoverAlign::default(),
            offset: OFFSET_PX,
            match_anchor_width: false,
            consume: false,
            on_close: None,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    pub fn side(mut self, side: PopoverSide) -> Self {
        self.side = side;
        self
    }

    pub fn align(mut self, align: PopoverAlign) -> Self {
        self.align = align;
        self
    }

    /// The gap to the anchor, in design pixels.
    pub fn offset(mut self, offset: f32) -> Self {
        self.offset = offset;
        self
    }

    /// At least as wide as the anchor.
    pub fn match_anchor_width(mut self) -> Self {
        self.match_anchor_width = true;
        self
    }

    /// The press that closes the popover does nothing else.
    pub fn consume_outside_press(mut self) -> Self {
        self.consume = true;
        self
    }

    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl Styled for Popover {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Popover {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

struct State {
    on_close: Option<CloseHandler>,
    _escape: Subscription,
}

impl State {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        layers::push(LayerKind::Popover, None, window, cx, |_, _, _, _, _| {});
        let layer = cx.entity_id();
        let window_id = window.window_handle().window_id();
        let this = cx.weak_entity();
        // The focus may be anywhere, so Escape is taken before it is
        // dispatched; only the last thing opened answers it.
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape"
                || event.keystroke.modifiers.modified()
                || window.window_handle().window_id() != window_id
                || !layers::is_top(layer, window, cx)
            {
                return;
            }
            let close = this.upgrade().and_then(|this| this.read(cx).on_close.clone());
            if let Some(close) = close {
                cx.stop_propagation();
                close(window, cx);
            }
        });
        Self { on_close: None, _escape: escape }
    }
}

impl RenderOnce for Popover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let state = window.use_keyed_state(self.id.clone(), cx, State::new);
        let layer = state.entity_id();
        let on_close = self.on_close;
        state.update(cx, |state, _| state.on_close = on_close.clone());

        let anchor = self.anchor;
        let gap = to_pixels(self.offset, window);
        let (corner, x) = match self.align {
            PopoverAlign::Start => (false, anchor.left()),
            PopoverAlign::End => (true, anchor.right()),
        };
        let (corner, position) = match (self.side, corner) {
            (PopoverSide::Below, false) => (Anchor::TopLeft, point(x, anchor.bottom() + gap)),
            (PopoverSide::Below, true) => (Anchor::TopRight, point(x, anchor.bottom() + gap)),
            (PopoverSide::Above, false) => (Anchor::BottomLeft, point(x, anchor.top() - gap)),
            (PopoverSide::Above, true) => (Anchor::BottomRight, point(x, anchor.top() - gap)),
        };
        // Over a modal, a press that closes the popover must not also close
        // the modal; the modal's backdrop sees to that itself.
        let consume = self.consume;

        let mut surface = surface_text(div(), TEXT_BASE, relative(1.5), window, cx)
            .id(self.id.clone())
            .test_support()
            .role(Role::Dialog)
            .aria_label(self.label)
            .occlude()
            .relative()
            .flex()
            .flex_col()
            .when(self.match_anchor_width, |this| this.min_w(anchor.size.width))
            .rounded(RADIUS_LG)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface_raised)
            .text_color(palette.content)
            .shadow(Elevation::Dropdown.shadows(window));
        surface.style().refine(&self.style);
        let surface = surface
            .children(self.children)
            .on_mouse_down_out(move |event, window, cx| {
                if anchor.contains(&event.position) || layers::covered_at(layer, event.position, window, cx) {
                    return;
                }
                if consume {
                    window.prevent_default();
                    cx.stop_propagation();
                }
                if let Some(close) = &on_close {
                    close(window, cx);
                }
            })
            .on_prepaint(move |bounds, window, cx| layers::set_bounds(layer, bounds, window, cx));

        let margin = to_pixels(VIEWPORT_MARGIN_PX, window);
        deferred(
            anchored().anchor(corner).position(position).snap_to_window_with_margin(margin).child(surface),
        )
        .with_priority(layers::priority(layer, window, cx))
    }
}
