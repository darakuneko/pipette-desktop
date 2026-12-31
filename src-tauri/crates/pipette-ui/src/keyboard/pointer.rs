// SPDX-License-Identifier: GPL-2.0-or-later
//! The pointer over the keyboard: hover, click, double click, the other
//! buttons, and dragging a keycode onto another slot.
//!
//! ```text
//! press (left button, no Ctrl/Shift/Cmd, on a slot)
//!   ──moves more than the threshold──▶ dragging (pointer captured, no hover)
//!   ──release──▶ idle (`Swap` when released over another slot)
//! dragging ──Escape / the window losing focus / keys that move / the
//!            keyboard going away──▶ idle
//! ```
//!
//! The release that ends a drag is no click. Only what is under the pointer
//! and visible counts: not a clipped part, nor one behind a popover or modal.

use gpui_kit::{
    Context, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Subscription, Window,
};

use super::data::{AuxButton, KeyboardEvent, Slot};
use super::fill::Part;
use super::scene::Hit;
use super::view::KeyboardView;

/// The movement, in design pixels, that turns a press into a drag.
pub const DRAG_THRESHOLD_PX: f32 = 4.;

struct Press {
    hit: Option<Hit>,
    at: Point<Pixels>,
    may_drag: bool,
    /// Another button went down during the press. The pressed button a move
    /// reports then no longer tells whether the left one is still down.
    other_button: bool,
}

struct Drag {
    source: Hit,
    target: Option<Hit>,
    /// Takes Escape before anything else does.
    _escape: Subscription,
}

#[derive(Default)]
pub(super) struct PointerState {
    hover: Option<Hit>,
    /// The key and part the last `HoverStart` named, until `HoverEnd`.
    reported: Option<(usize, Part)>,
    press: Option<Press>,
    aux: Option<(usize, AuxButton)>,
    drag: Option<Drag>,
    /// The next left release ends a cancelled drag and is no click.
    swallow: bool,
    /// The key and part of the last click, which a double click repeats.
    clicked: Option<(usize, Part)>,
}

impl PointerState {
    pub(super) fn hovered(&self) -> Option<Slot> {
        self.hover.map(|hit| hit.slot)
    }

    pub(super) fn hover_hit(&self) -> Option<Hit> {
        self.hover
    }

    pub(super) fn dragging(&self) -> Option<(Slot, Option<Slot>)> {
        self.drag.as_ref().map(|drag| (drag.source.slot, drag.target.map(|hit| hit.slot)))
    }

    /// The shapes of the dragged key and of the one under it.
    pub(super) fn dragged_shapes(&self) -> Option<(usize, Option<usize>)> {
        self.drag.as_ref().map(|drag| (drag.source.shape, drag.target.map(|hit| hit.shape)))
    }

    /// Keeps a press from turning into a drag.
    pub(super) fn forbid_drag(&mut self) {
        if let Some(press) = &mut self.press {
            press.may_drag = false;
        }
    }
}

fn aux_button(button: MouseButton) -> Option<AuxButton> {
    match button {
        MouseButton::Middle => Some(AuxButton::Middle),
        MouseButton::Right => Some(AuxButton::Right),
        _ => None,
    }
}

impl KeyboardView {
    /// The key at a point of the window; `over` is whether the pointer is on
    /// the visible keyboard there.
    fn hit_at(&self, at: Point<Pixels>, over: bool) -> Option<Hit> {
        if !over || !self.area.contains(&at) {
            return None;
        }
        let offset = at - self.area.origin;
        let design = (
            self.scene.bounds.origin_x + f64::from(offset.x.as_f32() / self.zoom),
            self.scene.bounds.origin_y + f64::from(offset.y.as_f32() / self.zoom),
        );
        self.scene.hit(design, self.props.marks.selected)
    }

    /// Whether a click on the key would do something: encoders answer the
    /// pointer also on a read-only keyboard.
    fn answers(&self, hit: Hit) -> bool {
        !self.props.options.read_only || matches!(hit.slot, Slot::Encoder(_))
    }

    pub(super) fn points_at_clickable(&self) -> bool {
        !self.props.options.read_only && self.pointer.hover.is_some()
    }

    fn update_hover(&mut self, hit: Option<Hit>, cx: &mut Context<Self>) {
        let old = self.pointer.hover;
        self.pointer.hover = hit;
        let outer_only = self.props.options.hover_outer_part_only;
        let shown = hit.filter(|&hit| self.answers(hit) && !(outer_only && hit.part == Part::Inner));
        if shown.map(|hit| (hit.shape, hit.part)) != self.pointer.reported {
            if self.pointer.reported.take().is_some() {
                cx.emit(KeyboardEvent::HoverEnd);
            }
            if let Some(Hit { slot, shape, part }) = shown
                && let Some(bounds) = self.shape_bounds(shape)
            {
                self.pointer.reported = Some((shape, part));
                cx.emit(KeyboardEvent::HoverStart { slot, shape, part, bounds });
            }
        }
        // Redraw only when what is drawn changes: the cursor, or a hover fill.
        let fills = self.props.options.hover_mask_parts || self.props.options.picker;
        if old.is_some() != hit.is_some() || (fills && old != hit) {
            cx.notify();
        }
    }

    /// The pointer left, or what was under it is no longer there.
    pub(super) fn end_hover(&mut self, cx: &mut Context<Self>) {
        self.update_hover(None, cx);
    }

    pub(super) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(button) = aux_button(event.button) {
            // Another button leaves a left press and a drag as they are.
            if let Some(press) = &mut self.pointer.press {
                press.other_button = true;
            }
            if self.pointer.drag.is_none() {
                let hit = self.hit_at(event.position, over);
                self.pointer.aux = hit.map(|hit| (hit.shape, button));
            }
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }
        self.pointer_focus = true;
        // A drag still running here lost its release.
        self.cancel_drag(window, cx);
        self.pointer.swallow = false;
        self.pointer.press = None;
        self.pointer.aux = None;
        if !over {
            self.pointer.clicked = None;
            return;
        }
        let hit = self.hit_at(event.position, over);
        let options = &self.props.options;
        let modifiers = event.modifiers;
        let may_drag = options.drag_swap
            && !options.read_only
            && hit.is_some()
            && !(modifiers.control || modifiers.shift || modifiers.platform);
        self.pointer.press = Some(Press { hit, at: event.position, may_drag, other_button: false });
        if let Some(Hit { slot, shape, part }) = hit {
            self.cursor = Some(shape);
            if let Some(bounds) = self.shape_bounds(shape) {
                cx.emit(KeyboardEvent::Press { slot, shape, part, bounds });
            }
        }
    }

    pub(super) fn mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left_only = self.pointer.press.as_ref().is_some_and(|press| !press.other_button);
        if event.pressed_button != Some(MouseButton::Left) && left_only {
            // The release happened where no event reached the widget.
            self.cancel_drag(window, cx);
            self.pointer.press = None;
        }
        if self.pointer.drag.is_none()
            && let Some(press) = &self.pointer.press
            && press.may_drag
            && let Some(hit) = press.hit
        {
            let moved = event.position - press.at;
            let distance = moved.x.as_f32().hypot(moved.y.as_f32());
            if distance > DRAG_THRESHOLD_PX * self.zoom {
                self.start_drag(hit, cx);
            }
        }
        let hit = self.hit_at(event.position, over);
        if let Some(drag) = &mut self.pointer.drag {
            if drag.target.map(|hit| hit.shape) != hit.map(|hit| hit.shape) {
                drag.target = hit;
                cx.notify();
            }
            return;
        }
        self.update_hover(hit, cx);
    }

    pub(super) fn mouse_up(
        &mut self,
        event: &MouseUpEvent,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hit = self.hit_at(event.position, over);
        if let Some(button) = aux_button(event.button) {
            let Some((shape, pressed)) = self.pointer.aux.take() else { return };
            if let Some(Hit { slot, part, .. }) = hit.filter(|hit| hit.shape == shape)
                && pressed == button
                && self.pointer.drag.is_none()
                && !self.props.options.read_only
                && let Some(bounds) = self.shape_bounds(shape)
            {
                cx.emit(KeyboardEvent::AuxClick { slot, shape, part, button, bounds });
                cx.stop_propagation();
            }
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }
        if let Some((source, _)) = self.pointer.dragging() {
            self.end_drag(Some(window), cx);
            if let Some(target) = hit
                && target.slot != source
            {
                cx.emit(KeyboardEvent::Swap { from: source, to: target.slot });
            }
            self.update_hover(hit, cx);
            cx.stop_propagation();
            return;
        }
        if std::mem::take(&mut self.pointer.swallow) {
            self.update_hover(hit, cx);
            cx.stop_propagation();
            return;
        }
        let Some(press) = self.pointer.press.take() else { return };
        if !over {
            self.end_hover(cx);
            return;
        }
        let same_key = press
            .hit
            .zip(hit)
            .filter(|(down, up)| down.shape == up.shape)
            .filter(|_| !self.props.options.read_only);
        let Some((down, up)) = same_key else {
            self.pointer.clicked = None;
            self.background_click(event.modifiers, cx);
            return;
        };
        // The inner rectangle takes the click when both ends were on it.
        let part = if down.part == up.part { up.part } else { Part::Outer };
        let repeated = self.pointer.clicked.replace((up.shape, part)) == Some((up.shape, part));
        self.click(up.shape, part, event.modifiers.into(), cx);
        if event.click_count == 2 && repeated {
            self.double_click(up.shape, part, cx);
        }
        cx.stop_propagation();
    }

    fn background_click(&self, modifiers: Modifiers, cx: &mut Context<Self>) {
        cx.emit(KeyboardEvent::BackgroundClick { modifiers: modifiers.into() });
    }

    fn start_drag(&mut self, source: Hit, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && view.update(cx, |view, cx| view.cancel_drag(window, cx)).unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        self.end_hover(cx);
        self.pointer.clicked = None;
        cx.emit(KeyboardEvent::DragStart { from: source.slot });
        self.pointer.drag = Some(Drag { source, target: Some(source), _escape: escape });
        cx.notify();
    }

    fn end_drag(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if self.pointer.drag.take().is_some() {
            self.pointer.press = None;
            if let Some(window) = window {
                window.release_pointer();
            }
            cx.emit(KeyboardEvent::DragEnd);
            cx.notify();
        }
    }

    /// Ends a drag without a swap; `false` when none runs.
    pub(super) fn cancel_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.pointer.drag.is_none() {
            return false;
        }
        self.end_drag(Some(window), cx);
        self.pointer.swallow = true;
        true
    }

    /// Forgets everything the pointer was doing, with the events that end it.
    pub(super) fn cancel_pointer(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let dragging = self.pointer.drag.is_some();
        self.end_drag(window, cx);
        self.pointer.swallow |= dragging;
        self.pointer.press = None;
        self.pointer.aux = None;
        self.pointer.clicked = None;
        self.end_hover(cx);
    }
}
