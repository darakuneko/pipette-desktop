// SPDX-License-Identifier: GPL-2.0-or-later
//! The focused keyboard: arrows move a cursor between keys, Home and End go
//! to the first and last, Enter and Space click the key (with Alt its inner
//! rectangle), F2 is the double click.

use gpui_kit::{Context, KeyDownEvent, Window};

use super::data::{ClickModifiers, KeyboardEvent, Slot};
use super::fill::Part;
use super::scene::Direction;
use super::view::KeyboardView;

impl KeyboardView {
    /// Where the cursor is: where it was put, else on the selected key, else
    /// on the first one.
    pub(super) fn cursor_slot(&self) -> Option<Slot> {
        let shown = |slot: &Slot| self.scene.find(*slot).is_some();
        self.cursor.filter(shown).or_else(|| self.props.marks.selected.filter(shown)).or_else(|| {
            let first = self.scene.edge(false)?;
            self.scene.shapes.get(first)?.slot
        })
    }

    fn move_cursor(&mut self, to: Option<usize>, cx: &mut Context<Self>) {
        let slot = to.and_then(|index| self.scene.shapes.get(index)?.slot);
        self.cursor = slot.or_else(|| self.cursor_slot());
        cx.notify();
    }

    pub(super) fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        let plain = !(modifiers.control || modifiers.platform || modifiers.alt || modifiers.shift);
        let Some(slot) = self.cursor_slot() else { return };
        let from = self.scene.find(slot);
        let direction = match keystroke.key.as_str() {
            "left" => Some(Direction::Left),
            "right" => Some(Direction::Right),
            "up" => Some(Direction::Up),
            "down" => Some(Direction::Down),
            _ => None,
        };
        match keystroke.key.as_str() {
            _ if direction.is_some() && plain => {
                let next = from.zip(direction).and_then(|(from, to)| self.scene.neighbour(from, to));
                self.move_cursor(next, cx);
            }
            "home" if plain => self.move_cursor(self.scene.edge(false), cx),
            "end" if plain => self.move_cursor(self.scene.edge(true), cx),
            "enter" | "space" | "f2" => {
                let masked = from.and_then(|i| self.scene.shapes.get(i)).is_some_and(|shape| shape.masked);
                let part = if modifiers.alt && masked { Part::Inner } else { Part::Outer };
                self.cursor = Some(slot);
                if keystroke.key == "f2" {
                    if let Some(bounds) = self.key_bounds(slot) {
                        cx.emit(KeyboardEvent::DoubleClick { slot, part, bounds });
                    }
                } else {
                    self.click(slot, part, ClickModifiers::from(modifiers), cx);
                }
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}
