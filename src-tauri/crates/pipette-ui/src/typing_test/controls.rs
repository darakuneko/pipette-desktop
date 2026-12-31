// SPDX-License-Identifier: GPL-2.0-or-later
//! The buttons of the test (TypingTestControlsRow.tsx).

use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div};
use pipette_typing_test::config::Mode;
use pipette_typing_test::run_state::RunStatus;

use super::ports::lock;
use super::screen::TypingScreen;
use crate::assets::IconName;
use crate::components::{Button, ButtonVariant};
use crate::i18n::Translate as _;
use crate::metrics::{ICON_SM, RADIUS_MD, rem, space};
use crate::theme::ActivePalette as _;

/// `h-8 rounded-md px-2.5` over the outlined toggle.
fn control(id: &'static str, label: gpui_kit::SharedString) -> Button {
    Button::new(id, label)
        .variant(ButtonVariant::ToggleInactive)
        .h(rem(32.))
        .px(rem(10.))
        .rounded(RADIUS_MD)
        .items_center()
}

pub(super) fn row(screen: &TypingScreen, status: RunStatus, cx: &mut Context<TypingScreen>) -> AnyElement {
    let palette = cx.palette();
    let entity = cx.entity();
    let imported = matches!(lock(&screen.host).config().mode, Mode::FileImport { .. });
    let mut buttons = div().flex().items_center().gap(space(2.));
    if imported {
        let waiting = matches!(status, RunStatus::Waiting | RunStatus::Countdown);
        if status == RunStatus::Running {
            let entity = entity.clone();
            buttons = buttons.child(
                control("typing-pause", cx.t("editor.typingTest.memory.pause"))
                    .icon(IconName::Pause)
                    .icon_size(ICON_SM)
                    .on_click(move |_, window, cx| entity.update(cx, |this, cx| this.pause(window, cx))),
            );
        } else if status == RunStatus::Paused || waiting && screen.memory.is_some() {
            let entity = entity.clone();
            buttons = buttons.child(
                control("typing-resume", cx.t("editor.typingTest.memory.resumeButton"))
                    .icon(IconName::Play)
                    .icon_size(ICON_SM)
                    .text_color(palette.accent)
                    .on_click(move |_, _, cx| entity.update(cx, |this, cx| this.ask_resume(cx))),
            );
        }
    }
    if status == RunStatus::Finished {
        let name = screen.current_name();
        let label =
            if name.is_empty() { cx.t("editor.typingTest.history.unnamed") } else { name.clone().into() };
        let entity = entity.clone();
        let button = control("typing-result-name", label)
            .icon(IconName::SquarePen)
            .icon_size(ICON_SM)
            .aria_label(cx.t("editor.typingTest.nameResult"))
            .on_click(move |_, window, cx| entity.update(cx, |this, cx| this.ask_name(window, cx)));
        buttons =
            buttons.child(if name.is_empty() { button.text_color(palette.content_muted) } else { button });
    }
    let (id, label) = if matches!(status, RunStatus::Running | RunStatus::Paused) {
        ("typing-restart", "editor.typingTest.restart")
    } else {
        ("typing-start", "editor.typingTest.nextTest")
    };
    buttons
        .child(
            control(id, cx.t(label))
                .on_click(move |_, window, cx| entity.update(cx, |this, cx| this.restart(window, cx))),
        )
        .into_any_element()
}
