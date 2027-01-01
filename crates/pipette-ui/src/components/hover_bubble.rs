// SPDX-License-Identifier: GPL-2.0-or-later
//! One tooltip shared by the hundreds of targets of a picker or a keyboard
//! (`useSharedHoverBubble`): it opens 300ms after the pointer comes to a
//! target, closes at once when it leaves, and lets the pointer through.
//!
//! The owner keeps an `Entity<HoverBubble>`, draws it once anywhere in its
//! view (outside a cached pane, so that opening it renders no pane again), and
//! calls [`HoverBubble::show`] and [`HoverBubble::hide`] from the targets'
//! hover events. Nothing is created per target.

use std::time::Duration;

use gpui_kit::{
    Bounds, Context, ElementId, IntoElement, Pixels, Render, SharedString, Styled as _, Task, Window, div,
};

use super::floating::Floating;
use super::layers;
use super::tooltip::{Side, TOOLTIP_PRIORITY, TooltipAlign, bubble, bubble_position, placed};
use crate::metrics::{TOOLTIP_DELAY_MS, TOOLTIP_MAX_WIDTH, TOOLTIP_OFFSET_PX};

struct Target {
    content: SharedString,
    bounds: Bounds<Pixels>,
    modals: usize,
}

pub struct HoverBubble {
    id: ElementId,
    shown: Option<Target>,
    pending: Option<Task<()>>,
    /// A target was entered by the pointer event being handled.
    entered: bool,
}

impl HoverBubble {
    /// `id` names the bubble.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), shown: None, pending: None, entered: false }
    }

    /// Shows `content` over `bounds` (the target's, in the window) once the
    /// pointer has stayed. A call for another target starts the delay again.
    pub fn show(
        &mut self,
        content: impl Into<SharedString>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = Target { content: content.into(), bounds, modals: layers::modal_count(window, cx) };
        // Moving between neighbours, GPUI may report the new target before
        // the old one is left: that leave must not cancel this delay.
        self.entered = true;
        let this = cx.entity();
        cx.defer(move |cx| this.update(cx, |this, _| this.entered = false));
        let delay = Duration::from_millis(TOOLTIP_DELAY_MS);
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, cx| {
                this.pending = None;
                this.shown = Some(target);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Closes the bubble and drops one that was about to open.
    pub fn hide(&mut self, cx: &mut Context<Self>) {
        if !self.entered {
            self.pending = None;
        }
        if self.shown.take().is_some() {
            cx.notify();
        }
    }

    /// Whether a bubble is on screen.
    pub fn is_shown(&self) -> bool {
        self.shown.is_some()
    }
}

impl Render for HoverBubble {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Nothing of it takes room in the owner's layout.
        let floating = Floating::new(div().absolute().size_0());
        let modals = layers::modal_count(window, cx);
        let Some(target) = self.shown.as_ref().filter(|target| modals <= target.modals) else {
            return floating;
        };
        let content = target.content.clone();
        let bounds = target.bounds;
        let id = self.id.clone();
        floating.surface(
            TOOLTIP_PRIORITY,
            move |_, window, cx| bubble(id, content, TOOLTIP_MAX_WIDTH, window, cx),
            move |_, size, window, cx| {
                let placed = placed(Side::Top, TooltipAlign::Center, TOOLTIP_OFFSET_PX, window);
                bubble_position(bounds, size, placed, crate::shell::content_bounds(window, cx))
            },
        )
    }
}
