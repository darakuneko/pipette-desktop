// SPDX-License-Identifier: GPL-2.0-or-later
//! The toggle switch of src/renderer/components/editors/modal-controls.tsx.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::Switch;
use gpui_kit::{
    Animation, AnimationExt as _, App, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::*,
};

use super::{child_id, focus_ring, keyed_focus};
use crate::metrics::{rem, space};
use crate::theme::{ActivePalette as _, color::hex};

/// The knob's left edge when off and when on (`translate-x-0.5`, `4.5`).
const KNOB_OFF: f32 = 2.;
const KNOB_ON: f32 = 18.;
const SLIDE: Duration = Duration::from_millis(150);

type ChangeHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A controlled switch: it shows `on` and reports the value asked for.
#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    /// The fixed name of the setting; the state is not part of it.
    label: SharedString,
    on: bool,
    disabled: bool,
    description: Option<SharedString>,
    on_change: Option<ChangeHandler>,
}

impl Toggle {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self { id: id.into(), label: label.into(), on, disabled: false, description: None, on_change: None }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

/// The value last drawn and how often it changed since the first draw.
struct Drawn {
    on: bool,
    changes: usize,
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let focus = keyed_focus(&self.id, window, cx);
        let on = self.on;
        let drawn = window.use_keyed_state(child_id(&self.id, "drawn"), cx, |_, _| Drawn { on, changes: 0 });
        if drawn.read(cx).on != on {
            drawn.update(cx, |drawn, _| {
                drawn.on = on;
                drawn.changes += 1;
            });
        }
        let changes = drawn.read(cx).changes;

        let at = if on { KNOB_ON } else { KNOB_OFF };
        let knob =
            div().absolute().top(rem(3.)).left(rem(at)).size(space(3.5)).rounded_full().bg(hex(0xffffff));
        let knob = if changes == 0 {
            knob.into_any_element()
        } else {
            let from = if on { KNOB_OFF } else { KNOB_ON };
            knob.with_animation(("slide", changes), Animation::new(SLIDE), move |knob, delta| {
                knob.left(rem(from + (at - from) * delta))
            })
            .into_any_element()
        };

        Switch::new(self.id)
            .track_focus(&focus)
            .checked(on)
            .disabled(self.disabled)
            .accessibility_label(self.label)
            .when_some(self.description, |this, text| this.aria_description(text))
            .relative()
            .flex_shrink_0()
            .w(space(9.))
            .h(space(5.))
            .rounded_full()
            .bg(if on { palette.accent } else { palette.edge })
            .when(!self.disabled, |this| this.cursor_pointer())
            .when(self.disabled, |this| this.opacity(0.5).cursor_not_allowed())
            .when_some(self.on_change, |this, on_change| {
                this.on_change(move |next, _, window, cx| on_change(next, window, cx))
            })
            .child(knob)
            .children(focus_ring(&focus, 999., window, cx))
    }
}
