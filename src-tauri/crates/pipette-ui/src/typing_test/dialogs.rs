// SPDX-License-Identifier: GPL-2.0-or-later
//! The finished run's name dialog and the resume dialog
//! (PauseResumeModal.tsx).

use std::rc::Rc;

use gpui_kit::component::input::InputState;
use gpui_kit::{AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement as _, Styled as _, div};
use pipette_i18n::Args;
use pipette_stats::zone::LocalZone;
use pipette_typing_test::results::result_name_chips;

use super::ports::lock;
use super::result_name;
use super::screen::TypingScreen;
use crate::components::{Button, ButtonVariant, Modal, ModalHeader, ModalHeaderStyle, RemStyled as _};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, MODAL_TYPING, TEXT_SM, space};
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

pub(super) fn name(
    screen: &TypingScreen,
    input: Entity<InputState>,
    cx: &mut Context<TypingScreen>,
) -> AnyElement {
    let entity = cx.entity();
    let chips = chips(screen, cx);
    let save = {
        let entity = entity.clone();
        Rc::new(move |window: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
            entity.update(cx, |this, cx| this.save_name(window, cx));
        })
    };
    result_name::modal(&input, chips, save, Rc::new(close(&entity)), cx)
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
