// SPDX-License-Identifier: GPL-2.0-or-later
//! The tooltip of src/renderer/components/ui/Tooltip.tsx: it opens on hover
//! and on focus after a delay, closes at once, and its bubble stays 8px inside
//! the window on every side.

use std::time::Duration;

use gpui_kit::{
    AnyElement, App, Bounds, Context, ElementId, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, Point, Refineable as _, Rems, RenderOnce, Role,
    SharedString, Size, StatefulInteractiveElement as _, StyleRefinement, Styled, Task, TestSupportExt as _,
    Window, div, point, px,
};

use super::floating::Floating;
use super::surface::surface_text;
use super::{Describe, RemStyled as _, child_id, layers};
use crate::metrics::{
    Elevation, LINE_XS, RADIUS_MD, TEXT_XS, TOOLTIP_DELAY_MS, TOOLTIP_MAX_WIDTH, TOOLTIP_OFFSET_PX,
    VIEWPORT_MARGIN_PX, space, to_pixels,
};
use crate::theme::ActivePalette as _;

/// Above every modal, popover and list.
pub(crate) const TOOLTIP_PRIORITY: usize = 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Top,
    Right,
    Bottom,
    Left,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TooltipAlign {
    Start,
    #[default]
    Center,
    End,
}

/// Where a bubble goes: beside `trigger` at `offset`, then kept inside
/// `viewport` with `margin` to spare (`computeBubblePosition`). A bubble
/// larger than the room is pinned to the near edge.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub side: Side,
    pub align: TooltipAlign,
    pub offset: Pixels,
    pub margin: Pixels,
}

pub fn bubble_position(
    trigger: Bounds<Pixels>,
    bubble: Size<Pixels>,
    placed: Placed,
    viewport: Bounds<Pixels>,
) -> Point<Pixels> {
    let Placed { side, align, offset, margin } = placed;
    let (mut left, mut top) = (px(0.), px(0.));
    match side {
        Side::Top => top = trigger.top() - bubble.height - offset,
        Side::Bottom => top = trigger.bottom() + offset,
        Side::Left => left = trigger.left() - bubble.width - offset,
        Side::Right => left = trigger.right() + offset,
    }
    match side {
        Side::Top | Side::Bottom => {
            left = match align {
                TooltipAlign::Start => trigger.left(),
                TooltipAlign::Center => trigger.center().x - bubble.width / 2.,
                TooltipAlign::End => trigger.right() - bubble.width,
            };
        }
        Side::Left | Side::Right => {
            top = match align {
                TooltipAlign::Start => trigger.top(),
                TooltipAlign::Center => trigger.center().y - bubble.height / 2.,
                TooltipAlign::End => trigger.bottom() - bubble.height,
            };
        }
    }
    let clamp = |value: Pixels, size: Pixels, start: Pixels, length: Pixels| {
        let low = start + margin;
        let high = low.max(start + length - size - margin);
        value.max(low).min(high)
    };
    point(
        clamp(left, bubble.width, viewport.left(), viewport.size.width),
        clamp(top, bubble.height, viewport.top(), viewport.size.height),
    )
}

/// The bubble of a tooltip (`BUBBLE_BASE`), without its width limit.
pub(crate) fn bubble(
    id: ElementId,
    content: SharedString,
    max_width: Rems,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let palette = cx.palette();
    surface_text(div(), TEXT_XS, LINE_XS, window, cx)
        .id(id)
        .test_support()
        .role(Role::Tooltip)
        .aria_label(content.clone())
        .max_w(max_width)
        .px(space(2.5))
        .py(space(1.5))
        .rounded(RADIUS_MD)
        .border_rem(1.)
        .border_color(palette.edge)
        .bg(palette.surface_alt)
        .shadow(Elevation::Dropdown.shadows(window))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.content)
        .child(content)
        .into_any_element()
}

/// Where a bubble drawn by the tooltips goes, at the window's zoom.
pub(crate) fn placed(side: Side, align: TooltipAlign, offset: f32, window: &Window) -> Placed {
    Placed { side, align, offset: to_pixels(offset, window), margin: to_pixels(VIEWPORT_MARGIN_PX, window) }
}

/// A trigger with its tooltip. The tooltip never changes the cursor, never
/// takes the focus, and its text is the trigger's description for screen
/// readers.
#[derive(IntoElement)]
pub struct Tooltip {
    id: ElementId,
    content: SharedString,
    trigger: Box<dyn FnOnce(SharedString) -> AnyElement>,
    side: Side,
    align: TooltipAlign,
    offset: f32,
    delay: Duration,
    disabled: bool,
    max_width: Rems,
    style: StyleRefinement,
}

impl Tooltip {
    /// `id` names the wrapper around `trigger`; the bubble is its `bubble`
    /// part ([`super::child_id`]).
    pub fn new(
        id: impl Into<ElementId>,
        content: impl Into<SharedString>,
        trigger: impl Describe + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            content: content.into(),
            trigger: Box::new(move |description| trigger.described(description)),
            side: Side::default(),
            align: TooltipAlign::default(),
            offset: TOOLTIP_OFFSET_PX,
            delay: Duration::from_millis(TOOLTIP_DELAY_MS),
            disabled: false,
            max_width: TOOLTIP_MAX_WIDTH,
            style: StyleRefinement::default(),
        }
    }

    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    pub fn align(mut self, align: TooltipAlign) -> Self {
        self.align = align;
        self
    }

    /// The gap to the trigger, in design pixels.
    pub fn offset(mut self, offset: f32) -> Self {
        self.offset = offset.max(0.);
        self
    }

    pub fn open_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn max_width(mut self, width: Rems) -> Self {
        self.max_width = width;
        self
    }
}

impl Styled for Tooltip {
    /// Styles the wrapper around the trigger.
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct State {
    open: bool,
    delay: Option<Task<()>>,
    focus: FocusHandle,
    focus_within: bool,
    /// The modals open when the pointer or the focus came; one opened later
    /// covers the trigger.
    modals: usize,
}

impl State {
    fn show(&mut self, delay: Duration, modals: usize, cx: &mut Context<Self>) {
        self.modals = modals;
        if self.open || self.delay.is_some() {
            return;
        }
        self.delay = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, cx| {
                this.delay = None;
                this.open = true;
                cx.notify();
            })
            .ok();
        }));
    }

    fn hide(&mut self, cx: &mut Context<Self>) {
        self.delay = None;
        if std::mem::take(&mut self.open) {
            cx.notify();
        }
    }
}

impl RenderOnce for Tooltip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| State {
            open: false,
            delay: None,
            focus: cx.focus_handle(),
            focus_within: false,
            modals: 0,
        });
        let delay = self.delay;
        let disabled = self.disabled;
        let modals = layers::modal_count(window, cx);
        let (focus, within, was_within, busy, covered) = {
            let state = state.read(cx);
            (
                state.focus.clone(),
                state.focus.contains_focused(window, cx),
                state.focus_within,
                state.open || state.delay.is_some(),
                modals > state.modals,
            )
        };
        // Hundreds of tooltips may be drawn: the state is written on a change.
        if within != was_within || (busy && (disabled || covered)) {
            state.update(cx, |state, cx| {
                state.focus_within = within;
                if disabled || covered && !within {
                    state.hide(cx);
                }
                if within != was_within {
                    if within && !disabled {
                        state.show(delay, modals, cx);
                    } else {
                        state.hide(cx);
                    }
                }
            });
        }

        let mut wrapper =
            div().id(self.id.clone()).test_support().track_focus(&focus).relative().flex().min_w_0();
        wrapper.style().refine(&self.style);
        let hover = state.clone();
        let wrapper = wrapper
            .child((self.trigger)(self.content.clone()))
            // A press on a part of the trigger that takes no focus leaves the
            // focus where it is.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_hover(move |hovered, window, cx| {
                let modals = layers::modal_count(window, cx);
                hover.update(cx, |state, cx| {
                    if *hovered && !disabled {
                        state.show(delay, modals, cx);
                    } else {
                        state.hide(cx);
                    }
                });
            });

        let floating = Floating::new(wrapper);
        if disabled || !state.read(cx).open {
            return floating;
        }
        let content = self.content;
        let max_width = self.max_width;
        let bubble_id = child_id(&self.id, "bubble");
        let (side, align, offset) = (self.side, self.align, self.offset);
        floating.surface(
            TOOLTIP_PRIORITY,
            move |_, window, cx| bubble(bubble_id, content, max_width, window, cx),
            move |trigger, size, window, cx| {
                let placed = placed(side, align, offset, window);
                bubble_position(trigger, size, placed, crate::shell::content_bounds(window, cx))
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::size;

    #[test]
    fn matches_the_renderer() {
        for (trigger, bubble, side, align, offset, viewport, expected) in CASES {
            let got = bubble_position(
                Bounds::new(point(px(trigger.0), px(trigger.1)), size(px(trigger.2), px(trigger.3))),
                size(px(bubble.0), px(bubble.1)),
                Placed { side: *side, align: *align, offset: px(*offset), margin: px(VIEWPORT_MARGIN_PX) },
                Bounds::new(Point::default(), size(px(viewport.0), px(viewport.1))),
            );
            let want = point(px(expected.0), px(expected.1));
            assert_eq!(got, want, "{trigger:?} {bubble:?} {side:?} {align:?}");
        }
    }

    // Recorded from `computeBubblePosition`: trigger (x, y, width, height),
    // bubble (width, height), side, align, offset, viewport, (left, top).
    include!("tooltip_cases.rs");
}
