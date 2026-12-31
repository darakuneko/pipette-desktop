// SPDX-License-Identifier: GPL-2.0-or-later
//! The keymap scale beside the keymap, typed over on a click.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _,
    Window, div,
};

use super::KeymapPane;
use super::toolbar::BUTTON_SIZE;
use crate::components::{RemStyled as _, TextInput};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, RADIUS_MD, TEXT_XS, rem};
use crate::state::{MAX_SCALE, MIN_SCALE, app_state};
use crate::theme::ActivePalette as _;

pub(super) struct ScaleEdit {
    input: Entity<InputState>,
    _events: Subscription,
}

impl KeymapPane {
    fn start_scale_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scale = app_state(cx).editor.read(cx).keymap_scale(cx);
        let value = format!("{}", (scale * 100.).round());
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit_scale(cx),
            _ => {}
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.scale_edit = Some(ScaleEdit { input, _events: events });
        cx.notify();
    }

    fn commit_scale(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.scale_edit.take() else { return };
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

    pub(super) fn scale_display(&self, scale: f64, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        if let Some(edit) = &self.scale_edit {
            return div()
                .w(rem(BUTTON_SIZE))
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        window.prevent_default();
                        this.scale_edit = None;
                        cx.notify();
                    }
                }))
                .child(TextInput::new("scale-input", &edit.input, cx.t("editor.keymap.zoomIn")))
                .into_any_element();
        }
        let text = format!("{}", (scale * 100.).round());
        div()
            .id("scale-display")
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
                this.start_scale_edit(window, cx);
            }))
            .child(text)
            .into_any_element()
    }
}
