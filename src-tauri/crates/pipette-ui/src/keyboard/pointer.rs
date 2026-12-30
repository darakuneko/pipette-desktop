// SPDX-License-Identifier: GPL-2.0-or-later
//! The pointer over the keyboard: hover, click, double click, the other
//! buttons, and dragging a keycode onto another slot.
//!
//! ```text
//! press (left button, no Ctrl/Shift/Cmd, on a slot)
//!   ──moves more than the threshold──▶ dragging (pointer captured)
//!   ──release──▶ idle (`Swap` when released over another slot)
//! dragging ──Escape / the window losing focus / a new layout──▶ idle
//! ```
//!
//! The release that ends a drag is no click.

use gpui_kit::{
    Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Subscription, Window,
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
}

struct Drag {
    source: Slot,
    target: Option<Slot>,
    /// Takes Escape before anything else does.
    _escape: Subscription,
}

#[derive(Default)]
pub(super) struct PointerState {
    hover: Option<Hit>,
    /// The key the last `HoverStart` named, until `HoverEnd`.
    reported: Option<Slot>,
    press: Option<Press>,
    aux: Option<(Slot, AuxButton)>,
    drag: Option<Drag>,
    /// The next left release ends a cancelled drag and is no click.
    swallow: bool,
}

impl PointerState {
    pub(super) fn hovered(&self) -> Option<Slot> {
        self.hover.map(|hit| hit.slot)
    }

    pub(super) fn hover_hit(&self) -> Option<Hit> {
        self.hover
    }

    pub(super) fn dragging(&self) -> Option<(Slot, Option<Slot>)> {
        self.drag.as_ref().map(|drag| (drag.source, drag.target))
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
    /// The key at a point of the window.
    fn hit_at(&self, at: Point<Pixels>) -> Option<Hit> {
        if !self.area.contains(&at) {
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
        let reported = hit.filter(|&hit| self.answers(hit) && !(outer_only && hit.part == Part::Inner));
        let slot = reported.map(|hit| hit.slot);
        if slot != self.pointer.reported {
            if self.pointer.reported.take().is_some() {
                cx.emit(KeyboardEvent::HoverEnd);
            }
            if let Some(hit) = reported
                && let Some(bounds) = self.key_bounds(hit.slot)
            {
                self.pointer.reported = Some(hit.slot);
                cx.emit(KeyboardEvent::HoverStart { slot: hit.slot, part: hit.part, bounds });
            }
        }
        // Redraw only when what is drawn changes: the cursor, or a hover fill.
        let fills = self.props.options.hover_mask_parts || self.props.options.picker;
        if old.is_some() != hit.is_some() || (fills && old != hit) {
            cx.notify();
        }
    }

    /// The pointer left the window, or the keys under it were replaced.
    pub(super) fn forget_hover(&mut self, cx: &mut Context<Self>) {
        if self.pointer.drag.is_none() {
            self.update_hover(None, cx);
        }
    }

    pub(super) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pointer.swallow = false;
        self.cancel_drag(window, cx);
        self.pointer.press = None;
        self.pointer.aux = None;
        if !over {
            return;
        }
        let hit = self.hit_at(event.position);
        if let Some(button) = aux_button(event.button) {
            self.pointer.aux = hit.map(|hit| (hit.slot, button));
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }
        let options = &self.props.options;
        let modifiers = event.modifiers;
        let may_drag = options.drag_swap
            && !options.read_only
            && hit.is_some()
            && !(modifiers.control || modifiers.shift || modifiers.platform);
        self.pointer.press = Some(Press { hit, at: event.position, may_drag });
        if let Some(hit) = hit {
            self.cursor = Some(hit.slot);
            if let Some(bounds) = self.key_bounds(hit.slot) {
                cx.emit(KeyboardEvent::Press { slot: hit.slot, part: hit.part, bounds });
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
        if event.pressed_button != Some(MouseButton::Left) {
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
                self.start_drag(hit.slot, cx);
            }
        }
        if self.pointer.drag.is_some() {
            let target = self.hit_at(event.position).map(|hit| hit.slot);
            if let Some(drag) = &mut self.pointer.drag
                && drag.target != target
            {
                drag.target = target;
                cx.notify();
            }
            return;
        }
        let hit = over.then(|| self.hit_at(event.position)).flatten();
        self.update_hover(hit, cx);
    }

    pub(super) fn mouse_up(
        &mut self,
        event: &MouseUpEvent,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(button) = aux_button(event.button) {
            let Some((slot, pressed)) = self.pointer.aux.take() else { return };
            let hit = over.then(|| self.hit_at(event.position)).flatten();
            if let Some(hit) = hit
                && pressed == button
                && hit.slot == slot
                && !self.props.options.read_only
                && let Some(bounds) = self.key_bounds(slot)
            {
                cx.emit(KeyboardEvent::AuxClick { slot, part: hit.part, button, bounds });
                cx.stop_propagation();
            }
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }
        if let Some((source, _)) = self.pointer.dragging() {
            let target = self.hit_at(event.position).map(|hit| hit.slot);
            self.end_drag(window, cx);
            if let Some(target) = target
                && target != source
            {
                cx.emit(KeyboardEvent::Swap { from: source, to: target });
            }
            cx.stop_propagation();
            return;
        }
        if std::mem::take(&mut self.pointer.swallow) {
            cx.stop_propagation();
            return;
        }
        let Some(press) = self.pointer.press.take() else { return };
        if !over {
            return;
        }
        let up = self.hit_at(event.position);
        let same_key = press
            .hit
            .zip(up)
            .filter(|(down, up)| down.shape == up.shape)
            .filter(|_| !self.props.options.read_only);
        let Some((down, up)) = same_key else {
            cx.emit(KeyboardEvent::BackgroundClick);
            return;
        };
        // The inner rectangle takes the click when both ends were on it.
        let part = if down.part == up.part { up.part } else { Part::Outer };
        self.click(up.slot, part, event.modifiers.into(), cx);
        if event.click_count == 2
            && let Some(bounds) = self.key_bounds(up.slot)
        {
            cx.emit(KeyboardEvent::DoubleClick { slot: up.slot, part, bounds });
        }
        cx.stop_propagation();
    }

    fn start_drag(&mut self, source: Slot, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && view.update(cx, |view, cx| view.cancel_drag(window, cx)).unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        cx.emit(KeyboardEvent::DragStart { from: source });
        self.pointer.drag = Some(Drag { source, target: Some(source), _escape: escape });
        cx.notify();
    }

    fn end_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pointer.drag.take().is_some() {
            self.pointer.press = None;
            window.release_pointer();
            cx.emit(KeyboardEvent::DragEnd);
            cx.notify();
        }
    }

    /// Ends a drag without a swap; `false` when none runs.
    pub(super) fn cancel_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.pointer.drag.is_none() {
            return false;
        }
        self.end_drag(window, cx);
        self.pointer.swallow = true;
        true
    }

    /// Forgets everything the pointer was doing.
    pub(super) fn cancel_pointer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_drag(window, cx);
        self.pointer.press = None;
        self.pointer.aux = None;
        self.forget_hover(cx);
    }
}
