// SPDX-License-Identifier: GPL-2.0-or-later
//! The keymap scale, typed over on a click (ScaleInput in
//! keymap-editor-toolbar.tsx): beside the keymap, and under the View Matrix's.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _,
    Window, div,
};

use super::toolbar::BUTTON_SIZE;
use crate::components::{RemStyled as _, TextInput};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, RADIUS_MD, TEXT_XS, rem};
use crate::state::{MAX_SCALE, MIN_SCALE, app_state};
use crate::theme::ActivePalette as _;

struct Edit {
    input: Entity<InputState>,
    _events: Subscription,
}

pub(super) struct ScaleField {
    /// The element ids of the number and of its input.
    display_id: SharedString,
    input_id: SharedString,
    edit: Option<Edit>,
    _subscriptions: [Subscription; 2],
}

impl ScaleField {
    pub(super) fn new(display_id: &'static str, input_id: &'static str, cx: &mut Context<Self>) -> Self {
        let state = app_state(cx);
        let (session, editor) = (state.session.clone(), state.editor.clone());
        let subscriptions =
            [cx.observe(&session, |_, _, cx| cx.notify()), cx.observe(&editor, |_, _, cx| cx.notify())];
        Self {
            display_id: display_id.into(),
            input_id: input_id.into(),
            edit: None,
            _subscriptions: subscriptions,
        }
    }

    /// Drops what was typed and not taken.
    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.edit.take().is_some() {
            cx.notify();
        }
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scale = app_state(cx).editor.read(cx).keymap_scale(cx);
        let value = format!("{}", (scale * 100.).round());
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit(cx),
            _ => {}
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.edit = Some(Edit { input, _events: events });
        cx.notify();
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.edit.take() else { return };
        // As parseInt: the digits at the start.
        let text = edit.input.read(cx).value();
        let digits: String = text.trim().chars().take_while(char::is_ascii_digit).collect();
        if let Ok(percent) = digits.parse::<u32>() {
            let scale = (f64::from(percent) / 100.).clamp(MIN_SCALE, MAX_SCALE);
            let editor = app_state(cx).editor.clone();
            editor.update(cx, |editor, cx| editor.set_keymap_scale(scale, cx));
        }
        cx.notify();
    }
}

impl Render for ScaleField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        if let Some(edit) = &self.edit {
            return div()
                .w(rem(BUTTON_SIZE))
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        window.prevent_default();
                        this.cancel(cx);
                    }
                }))
                .child(TextInput::new(self.input_id.clone(), &edit.input, cx.t("editor.keymap.zoomIn")))
                .into_any_element();
        }
        let scale = app_state(cx).editor.read(cx).keymap_scale(cx);
        let text = format!("{}", (scale * 100.).round());
        div()
            .id(self.display_id.clone())
            .test_support()
            .role(gpui_kit::Role::Button)
            .aria_label(text.clone())
            .size(rem(BUTTON_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(RADIUS_MD)
            .border_rem(1.)
            .border_color(palette.edge)
            .cursor_pointer()
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content_secondary)
            .hover(move |style| style.text_color(palette.content))
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.start(window, cx);
            }))
            .child(text)
            .into_any_element()
    }
}
