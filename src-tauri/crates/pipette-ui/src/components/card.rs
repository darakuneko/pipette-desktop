// SPDX-License-Identifier: GPL-2.0-or-later
//! The card a keyboard sits in (KeyboardPane.tsx): the drawing, the layer's
//! name under it and, on the right, what is selected.

use std::time::Duration;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    Window, div,
};

use super::RemStyled as _;
use crate::keyboard::{FLASH_DURATION, KeyboardView, flash_opacity, keyboard};
use crate::metrics::{RADIUS_XL, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;
use crate::theme::color::mix_srgb;

/// The narrowest card (`min-w-keyboard-pane`).
const MIN_WIDTH: f32 = 280.;

pub(crate) struct Card {
    pub(crate) id: &'static str,
    pub(crate) layer_label: SharedString,
    pub(crate) label_color: Option<gpui_kit::Rgba>,
    /// The selected place and its keycode.
    pub(crate) selected: Option<(String, String)>,
    /// A control at the right end of the layer's name.
    pub(crate) footer_extra: Option<AnyElement>,
}

impl Card {
    /// The card around `board`. Clicks on it stay in it; `on_background` is
    /// called for a click on the card beside the keyboard. With `flash`, the
    /// frame and the layer's name light up in the accent once for each new
    /// value of it (`layer-switch-flash`).
    pub(crate) fn render(
        self,
        board: &Entity<KeyboardView>,
        on_background: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
        flash: Option<u64>,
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
        let label = div()
            .id("layer-label")
            .test_support()
            .aria_label(self.layer_label.clone())
            .text_color(self.label_color.unwrap_or(palette.content_muted))
            .child(self.layer_label);
        let label = match flash {
            None => label.into_any_element(),
            Some(change) => {
                let (accent, muted) = (palette.accent, palette.content_muted);
                label
                    .with_animation(("layer-label-flash", change), flash_animation(), move |label, delta| {
                        let lit = lit(delta);
                        label.text_color(mix_srgb(accent, lit, muted, 1. - lit))
                    })
                    .into_any_element()
            }
        };
        // Over the card's own border, which a child of the card would lie
        // under.
        let ring = flash.map(|change| {
            div()
                .id("layer-switch-flash")
                .test_support()
                .absolute()
                .top_0()
                .right_0()
                .bottom_0()
                .left_0()
                .rounded(RADIUS_XL)
                .border_rem(2.)
                .border_color(palette.accent)
                .with_animation(("layer-flash", change), flash_animation(), |ring, delta| {
                    ring.opacity(lit(delta))
                })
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
            .child(label)
            .children(selected)
            .children(self.footer_extra);
        let drawing = div()
            .id("keyboard-area")
            .on_click(|_, _, cx| cx.stop_propagation())
            .flex_none()
            .w(size.width)
            .h(size.height)
            .child(keyboard(board, window, cx));
        let card = div()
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
            .child(footer.w_full());
        div().relative().flex_none().child(card).children(ring).into_any_element()
    }
}

fn flash_animation() -> Animation {
    Animation::new(FLASH_DURATION)
}

/// How much of the accent shows `delta` into the flash.
fn lit(delta: f32) -> f32 {
    flash_opacity(Duration::from_secs_f32(FLASH_DURATION.as_secs_f32() * delta)).unwrap_or(0.)
}
