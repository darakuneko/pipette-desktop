// SPDX-License-Identifier: GPL-2.0-or-later
//! The focused keyboard: arrows move a cursor between keys, Home and End go
//! to the first and last, Enter and Space click the key (with Ctrl/Cmd or
//! Shift as a click would, with Alt on its inner rectangle), F2 is the double
//! click. Anything else goes on to the app, and a held key acts once.

use gpui_kit::{Context, KeyDownEvent, Window};

use super::data::ClickModifiers;
use super::fill::Part;
use super::scene::Direction;
use super::view::KeyboardView;

impl KeyboardView {
    /// Whether the keyboard takes the focus and the keys.
    pub(super) fn takes_keys(&self) -> bool {
        self.props.options.keyboard_access && !self.props.options.read_only
    }

    /// Whether the keyboard focus ring shows around the key the cursor is on:
    /// for a focus the keys are used with, not one a press of the pointer
    /// gave, even once a key such as Escape follows it.
    pub fn ringed(&self, window: &Window) -> bool {
        self.takes_keys()
            && self.focus.is_focused(window)
            && window.last_input_was_keyboard()
            && !self.pointer_focus
    }

    /// The key the cursor is on: where it was put, else on the selected key,
    /// else on the first one.
    pub(super) fn cursor_at(&self) -> Option<usize> {
        let shown = |index: &usize| self.scene.shapes.get(*index).is_some_and(|shape| shape.slot.is_some());
        self.cursor
            .filter(shown)
            .or_else(|| self.scene.find(self.props.marks.selected?))
            .or_else(|| self.scene.edge(false))
    }

    fn move_cursor(&mut self, to: Option<usize>, cx: &mut Context<Self>) {
        self.cursor = to.or_else(|| self.cursor_at());
        cx.notify();
    }

    pub(super) fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        let held_for_multi_select = modifiers.control || modifiers.platform || modifiers.shift;
        let plain = !(held_for_multi_select || modifiers.alt || modifiers.function);
        let Some(at) = self.cursor_at() else { return };
        let masked = self.scene.shapes.get(at).is_some_and(|shape| shape.masked);
        let direction = match keystroke.key.as_str() {
            "left" => Some(Direction::Left),
            "right" => Some(Direction::Right),
            "up" => Some(Direction::Up),
            "down" => Some(Direction::Down),
            _ => None,
        };
        // Alt picks the inner rectangle, so it means nothing on another key.
        let activates = !modifiers.function && (masked || !modifiers.alt);
        // Moving or acting with the keys takes over from the pointer.
        if direction.is_some() || matches!(keystroke.key.as_str(), "home" | "end" | "enter" | "space" | "f2")
        {
            self.pointer_focus = false;
            cx.notify();
        }
        match keystroke.key.as_str() {
            _ if direction.is_some() && plain => {
                let next = direction.and_then(|to| self.scene.neighbour(at, to));
                self.move_cursor(next, cx);
            }
            "home" if plain => self.move_cursor(self.scene.edge(false), cx),
            "end" if plain => self.move_cursor(self.scene.edge(true), cx),
            "enter" | "space" if activates => {
                if !event.is_held {
                    self.cursor = Some(at);
                    let part = if modifiers.alt { Part::Inner } else { Part::Outer };
                    self.click(at, part, ClickModifiers::from(modifiers), cx);
                    cx.notify();
                }
            }
            "f2" if activates && !held_for_multi_select => {
                if !event.is_held {
                    self.cursor = Some(at);
                    let part = if modifiers.alt { Part::Inner } else { Part::Outer };
                    self.double_click(at, part, cx);
                    cx.notify();
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}
