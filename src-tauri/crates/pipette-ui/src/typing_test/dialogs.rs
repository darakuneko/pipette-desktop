// SPDX-License-Identifier: GPL-2.0-or-later
//! The result name and resume dialogs (ResultNameModal.tsx and
//! PauseResumeModal.tsx).

use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyElement, Context, Entity, Focusable as _, FontWeight, IntoElement, ParentElement as _, SharedString,
    Styled as _, div,
};
use pipette_i18n::Args;
use pipette_stats::zone::LocalZone;
use pipette_typing_test::results::result_name_chips;

use super::ports::lock;
use super::screen::TypingScreen;
use crate::components::{
    Button, ButtonVariant, Modal, ModalHeader, ModalHeaderStyle, RemStyled as _, TextInput,
};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, MODAL_TYPING, RADIUS_MD, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

fn close(entity: &Entity<TypingScreen>) -> impl Fn(&mut gpui_kit::Window, &mut gpui_kit::App) + 'static {
    let entity = entity.clone();
    move |window, cx| entity.update(cx, |this, cx| this.close_dialog(window, cx))
}

/// The quick-insert texts of the finished result.
fn chips(screen: &TypingScreen, cx: &Context<TypingScreen>) -> Vec<String> {
    let host = lock(&screen.host);
    let Some(result) = host.finished_result() else { return Vec::new() };
    let device = Some(screen.device_name.as_str()).filter(|name| !name.is_empty());
    result_name_chips(result, &|key| cx.t(key).to_string(), device, &LocalZone::system())
}

/// `chip` as it goes in at the caret, joined to what stands before it.
fn joined(before: &str, chip: &str) -> String {
    if before.is_empty() || before.ends_with('_') { chip.to_owned() } else { format!("_{chip}") }
}

pub(super) fn name(
    screen: &TypingScreen,
    input: Entity<InputState>,
    cx: &mut Context<TypingScreen>,
) -> AnyElement {
    let entity = cx.entity();
    let palette = cx.palette();
    let title = cx.t("editor.typingTest.nameModal.title");
    let chips = chips(screen, cx);
    let buttons = chips.into_iter().enumerate().map(|(at, chip)| {
        let input = input.clone();
        let label: SharedString = chip.into();
        Button::new(("typing-name-chip", at), label.clone())
            .rounded(RADIUS_MD)
            .px(space(2.))
            .py(space(1.))
            .text_size(TEXT_XS)
            .on_click(move |_, window, cx| {
                input.update(cx, |input, cx| {
                    let start = input.cursor().saturating_sub(input.selected_value().len());
                    let value = input.value();
                    let text = joined(value.get(..start).unwrap_or(&value), &label);
                    input.insert(text, window, cx);
                    input.focus(window, cx);
                });
            })
    });
    let save = {
        let entity = entity.clone();
        Button::new("typing-name-save", cx.t("common.save"))
            .variant(ButtonVariant::Primary)
            .on_click(move |_, window, cx| entity.update(cx, |this, cx| this.save_name(window, cx)))
    };
    let cancel = {
        let close = close(&entity);
        Button::new("typing-name-cancel", cx.t("common.cancel"))
            .on_click(move |_, window, cx| close(window, cx))
    };
    Modal::new("typing-name", title.clone())
        .width(rem(448.))
        .escape_from_input()
        .initial_focus(&input.focus_handle(cx))
        .on_close(close(&entity))
        .child(ModalHeader::new(title, "typing-name-close", close(&entity)).style(ModalHeaderStyle::Divided))
        .child(
            div()
                .flex()
                .flex_col()
                .p(space(4.))
                .child(
                    TextInput::new("typing-name-input", &input, cx.t("editor.typingTest.nameResult"))
                        .placeholder(cx.t("editor.typingTest.history.unnamed")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(space(2.))
                        .mt(space(3.))
                        .text_color(palette.content_secondary)
                        .children(buttons),
                )
                .child(div().flex().justify_end().gap(space(2.)).mt(space(5.)).child(cancel).child(save)),
        )
        .into_any_element()
}

pub(super) fn resume(screen: &TypingScreen, cx: &mut Context<TypingScreen>) -> AnyElement {
    let entity = cx.entity();
    let palette = cx.palette();
    let title = cx.t("editor.typingTest.memory.resumeTitle");
    // The paused test is restored, so the run shows where it stands.
    let (current, total) = {
        let host = lock(&screen.host);
        (host.state().current_word_index, host.state().words.len())
    };
    let body = cx.t_args(
        "editor.typingTest.memory.resumeBody",
        &Args::new().with("current", current).with("total", total),
    );
    let button =
        |id: &'static str,
         label: &str,
         act: fn(&mut TypingScreen, &mut gpui_kit::Window, &mut Context<TypingScreen>)| {
            let entity = entity.clone();
            Button::new(id, cx.t(label))
                .on_click(move |_, window, cx| entity.update(cx, |this, cx| act(this, window, cx)))
        };
    let footer = div()
        .flex()
        .justify_end()
        .gap(space(2.))
        .px(space(4.))
        .py(space(3.))
        .border_top_rem(1.)
        .border_color(palette.edge)
        .child(button(
            "typing-resume-restart",
            "editor.typingTest.memory.restart",
            TypingScreen::restart_from_start,
        ))
        .child(
            button("typing-resume-resume", "editor.typingTest.memory.resume", TypingScreen::resume)
                .variant(ButtonVariant::AccentOutline),
        );
    Modal::new("typing-resume", title.clone())
        .width(MODAL_TYPING)
        .on_close(close(&entity))
        .child(
            ModalHeader::new(title.clone(), "typing-resume-close", close(&entity))
                .style(ModalHeaderStyle::Divided),
        )
        .child(
            div()
                .px(space(5.))
                .py(space(4.))
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .font_weight(FontWeight::NORMAL)
                .text_color(palette.content_secondary)
                .child(body),
        )
        .child(footer)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::joined;

    #[test]
    fn a_chip_is_joined_to_the_text_before_it() {
        assert_eq!(joined("", "a"), "a");
        assert_eq!(joined("x", "a"), "_a");
        assert_eq!(joined("x_", "a"), "a");
    }
}
