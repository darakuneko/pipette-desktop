// SPDX-License-Identifier: GPL-2.0-or-later
//! The card a keyboard sits in (KeyboardPane.tsx): the drawing, the layer's
//! name under it and, on the right, what is selected.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
};

use crate::components::RemStyled as _;
use crate::keyboard::{KeyboardView, keyboard};
use crate::metrics::{RADIUS_XL, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// The narrowest card (`min-w-keyboard-pane`).
const MIN_WIDTH: f32 = 280.;

pub(super) struct Card {
    pub(super) id: &'static str,
    pub(super) layer_label: SharedString,
    pub(super) label_color: Option<gpui_kit::Rgba>,
    /// The selected place and its keycode.
    pub(super) selected: Option<(String, String)>,
}

impl Card {
    /// The card around `board`. Clicks on it stay in it; `on_background` is
    /// called for a click on the card beside the keyboard.
    pub(super) fn render(
        self,
        board: &Entity<KeyboardView>,
        on_background: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
        overlay: Option<AnyElement>,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let palette = cx.palette();
        let size = board.read(cx).size(window);
        let selected = self.selected.map(|(place, code)| {
            div()
                .id("selected-keycode")
                .test_support()
                .flex()
                .gap(space(1.5))
                .child(place)
                .child(div().font_family(cx.theme().mono_font_family.clone()).child(code))
        });
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .px(rem(5.))
            // `leading-none`.
            .text_size(TEXT_XS)
            .line_height(TEXT_XS)
            .text_color(palette.content_muted)
            .child(
                div()
                    .id("layer-label")
                    .test_support()
                    .aria_label(self.layer_label.clone())
                    .text_color(self.label_color.unwrap_or(palette.content_muted))
                    .child(self.layer_label),
            )
            .children(selected);
        let drawing = div()
            .id("keyboard-area")
            .on_click(|_, _, cx| cx.stop_propagation())
            .flex_none()
            .w(size.width)
            .h(size.height)
            .child(keyboard(board, window, cx));
        div()
            .id(self.id)
            .test_support()
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .min_w(rem(MIN_WIDTH))
            .rounded(RADIUS_XL)
            .border_rem(2.)
            .border_color(palette.edge_subtle)
            .bg(palette.surface_alt)
            .px(space(5.))
            .pt(space(3.))
            .pb(space(2.))
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                on_background(event, window, cx);
            })
            .child(drawing)
            .child(footer.w_full())
            .children(overlay)
            .into_any_element()
    }
}
