// SPDX-License-Identifier: GPL-2.0-or-later
//! The single-line text input (`INPUT` in the design rules): GPUI Kit's
//! input in the app's sizes. Focus shows as an accent border.

use gpui_kit::base::input::{InputBaseState, InputModeKind};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    App, AppContext as _, ElementId, Entity, FontWeight, IntoElement, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::*,
};

use super::{RemStyled as _, child_id};
use crate::metrics::{LINE_SM, LINE_XS, RADIUS, RADIUS_LG, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// Gives the state the placeholder of this frame when it has another.
pub(crate) fn follow_placeholder<M: InputModeKind>(
    id: &ElementId,
    state: &Entity<InputBaseState<M>>,
    placeholder: SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    let set = window.use_keyed_state(child_id(id, "placeholder"), cx, |_, _| SharedString::default());
    if *set.read(cx) != placeholder {
        set.update(cx, |set, _| *set = placeholder.clone());
        state.update(cx, |state, cx| state.set_placeholder(placeholder, window, cx));
    }
}

/// The state of one input: its text, caret and selection.
pub fn new_input_state(window: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx))
}

/// An input showing `state`. While it has the focus, Escape does not close
/// the modal around it.
#[derive(IntoElement)]
pub struct TextInput {
    id: ElementId,
    state: Entity<InputState>,
    label: SharedString,
    placeholder: Option<SharedString>,
    disabled: bool,
    compact: bool,
    tall: bool,
}

impl TextInput {
    pub fn new(id: impl Into<ElementId>, state: &Entity<InputState>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            label: label.into(),
            placeholder: None,
            disabled: false,
            compact: false,
            tall: false,
        }
    }

    /// The text shown while the input is empty. Passed on each frame, so that
    /// it follows the language.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The small text of a panel's row (`rounded-lg px-3 py-1.5 text-xs`).
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The higher field of a form (`px-3 py-2 text-sm`).
    pub fn tall(mut self) -> Self {
        self.tall = true;
        self
    }
}

impl RenderOnce for TextInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        if let Some(placeholder) = self.placeholder {
            follow_placeholder(&self.id, &self.state, placeholder, window, cx);
        }
        let input = Input::new(&self.state).id(self.id).aria_label(self.label).disabled(self.disabled);
        // `Input::h` is the height of a multi-line input; the frame's is the
        // style's.
        let (compact, tall) = (self.compact, self.tall);
        Styled::h(input, rem(if tall { 38. } else { 30. }))
            .px(space(if compact || tall { 3. } else { 2.5 }))
            .py(space(if tall { 2. } else { 1. }))
            .rounded(if compact { RADIUS_LG } else { RADIUS })
            .border_rem(1.)
            .bg(palette.surface)
            .text_size(if compact { TEXT_XS } else { TEXT_SM })
            .line_height(if compact { LINE_XS } else { LINE_SM })
            .text_color(palette.content)
            .when(self.disabled, |this| this.cursor_default())
    }
}

/// The field a name is changed in, where the name stands: underlined only
/// (`border-b bg-transparent px-1`).
#[derive(IntoElement)]
pub struct NameInput {
    id: ElementId,
    state: Entity<InputState>,
    label: SharedString,
    bold: bool,
    small: bool,
}

impl NameInput {
    pub fn new(id: impl Into<ElementId>, state: &Entity<InputState>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), state: state.clone(), label: label.into(), bold: false, small: false }
    }

    /// For a name that is shown semibold.
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    /// The layer list's `text-xs`, without the padding at the sides.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
}

impl RenderOnce for NameInput {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let line = if self.small { LINE_XS } else { LINE_SM };
        let input = Input::new(&self.state).id(self.id).aria_label(self.label).appearance(false);
        let input = Styled::h(input, line)
            .w_full()
            .p_0()
            .when(!self.small, |this| this.px(space(1.)))
            .text_size(if self.small { TEXT_XS } else { TEXT_SM })
            .line_height(line)
            .text_color(palette.content)
            .when(self.bold, |this| this.font_weight(FontWeight::SEMIBOLD));
        div().w_full().border_bottom_rem(1.).border_color(palette.accent).child(input)
    }
}
