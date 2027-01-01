// SPDX-License-Identifier: GPL-2.0-or-later
//! The multi-line text field of the macro and JSON editors (`rounded border
//! border-edge bg-surface-dim p-2 font-mono`).

use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Size};
use gpui_kit::{
    App, AppContext as _, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, TestSupportExt as _, Window, div, prelude::*, relative,
};

use super::RemStyled as _;
use super::text_input::follow_placeholder;
use crate::metrics::{RADIUS, TEXT_SM, TEXT_XS, space};
use crate::theme::ActivePalette as _;

/// The state of one textarea, `rows` lines high.
pub fn new_textarea_state(window: &mut Window, cx: &mut App, rows: usize) -> Entity<TextareaState> {
    cx.new(|cx| TextareaState::new(window, cx).rows(rows))
}

/// A textarea showing `state`. While it has the focus, Escape does not close
/// the modal around it.
#[derive(IntoElement)]
pub struct TextArea {
    id: ElementId,
    state: Entity<TextareaState>,
    label: SharedString,
    placeholder: Option<SharedString>,
    disabled: bool,
    small: bool,
}

impl TextArea {
    pub fn new(
        id: impl Into<ElementId>,
        state: &Entity<TextareaState>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            label: label.into(),
            placeholder: None,
            disabled: false,
            small: false,
        }
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The JSON editor's `text-xs leading-relaxed`.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
}

impl RenderOnce for TextArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        if let Some(placeholder) = self.placeholder {
            follow_placeholder(&self.id, &self.state, placeholder, window, cx);
        }
        // The Kit pads the text by 4px at the sides of its smallest size; with
        // the frame's own padding that is the 8px of `p-2` all round.
        let input =
            Textarea::new(&self.state).with_size(Size::XSmall).aria_label(self.label).disabled(self.disabled);
        let input = Styled::w_full(input)
            .px(space(1.))
            .py(space(2.))
            .rounded(RADIUS)
            .border_rem(1.)
            .bg(palette.surface_dim)
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(palette.content)
            .map(|this| {
                if self.small {
                    this.text_size(TEXT_XS).line_height(relative(1.625))
                } else {
                    this.text_size(TEXT_SM)
                }
            });
        div().id(self.id).test_support().flex().flex_col().w_full().child(input)
    }
}
