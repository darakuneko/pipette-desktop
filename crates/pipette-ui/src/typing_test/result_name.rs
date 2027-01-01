// SPDX-License-Identifier: GPL-2.0-or-later
//! The dialog naming a result (ResultNameModal.tsx), used for the finished
//! run and for a row of the history.

use std::rc::Rc;

use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyElement, App, Entity, Focusable as _, IntoElement, ParentElement as _, SharedString, Styled as _,
    Window, div,
};

use crate::components::{Button, ButtonVariant, Modal, ModalHeader, ModalHeaderStyle, TextInput};
use crate::i18n::Translate as _;
use crate::metrics::{RADIUS_MD, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

pub(super) type Act = Rc<dyn Fn(&mut Window, &mut App)>;

/// `chip` as it goes in at the caret, joined to what stands before it.
fn joined(before: &str, chip: &str) -> String {
    if before.is_empty() || before.ends_with('_') { chip.to_owned() } else { format!("_{chip}") }
}

/// The dialog over `input`, with its quick-insert `chips`.
pub(super) fn modal(
    input: &Entity<InputState>,
    chips: Vec<String>,
    save: Act,
    close: Act,
    cx: &App,
) -> AnyElement {
    let palette = cx.palette();
    let title = cx.t("editor.typingTest.nameModal.title");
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
    let save = Button::new("typing-name-save", cx.t("common.save"))
        .variant(ButtonVariant::Primary)
        .on_click(move |_, window, cx| save(window, cx));
    let on = |close: &Act| {
        let close = Rc::clone(close);
        move |window: &mut Window, cx: &mut App| close(window, cx)
    };
    let cancel = {
        let close = on(&close);
        Button::new("typing-name-cancel", cx.t("common.cancel"))
            .on_click(move |_, window, cx| close(window, cx))
    };
    Modal::new("typing-name", title.clone())
        .width(rem(448.))
        .escape_from_input()
        .initial_focus(&input.focus_handle(cx))
        .on_close(on(&close))
        .child(ModalHeader::new(title, "typing-name-close", on(&close)).style(ModalHeaderStyle::Divided))
        .child(
            div()
                .flex()
                .flex_col()
                .p(space(4.))
                .child(
                    TextInput::new("typing-name-input", input, cx.t("editor.typingTest.nameResult"))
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
